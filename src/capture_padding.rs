// Part 2 on real traffic: inserts chaff into the captured client PCAPs,
// writes the padded PCAPs, and correlates them against the unmodified exit
// PCAPs with all three methods.
//
// In Tor the guard drops the client's padding cells, so the adversary at the
// client sees the chaff and the adversary at the exit does not. That is why
// only the client side is padded.

use crate::correlation::{cross_correlation, dtw_similarity, pearson_correlation};
use crate::evaluation::{METHODS, PairScore, top1_accuracy};
use crate::padding::{
    adaptive_padding, constant_rate_delays, constant_rate_padding, random_padding,
};
use crate::pcap::read_timestamps_from_file;
use crate::traffic::calculate_ipats;

use pcap_file::pcap::{PcapPacket, PcapReader, PcapWriter};

use std::error::Error;
use std::fs::{self, File};
use std::io::{BufReader, BufWriter};
use std::path::{Path, PathBuf};
use std::time::Duration;

// The captured datasets that are padded: the three networks with the
// curl-like traffic. (The Markov captures are left out: the attack is already
// at chance there, and their flows are 10-20 times longer.)
const DATASETS: [(&str, &str); 3] = [
    ("docker", "data/pcaps/docker"),
    ("shadow", "data/pcaps/shadow"),
    ("tornet", "data/pcaps/tornet"),
];

const PADDED_DIR: &str = "data/pcaps/padded";

// The same settings as the unpadded evaluation (evaluation.rs).
const MAX_LAG: i32 = 10;

// Every client against every exit, as evaluation::evaluate_pairs, except that
// an undefined Pearson or cross-correlation scores 0. Constant-rate padding
// makes every gap of the client flow the same, and Pearson is undefined for a
// sequence without variance: the method then has no signal to go on.
fn evaluate_pairs(
    clients: &[Vec<u64>],
    exits: &[Vec<u64>],
) -> Result<Vec<PairScore>, &'static str> {
    let mut pairs = Vec::new();
    for (i, client) in clients.iter().enumerate() {
        for (j, exit) in exits.iter().enumerate() {
            let shorter = client.len().min(exit.len());
            let pearson = pearson_correlation(&client[..shorter], &exit[..shorter]).unwrap_or(0.0);
            let overlap = (shorter * 9).div_ceil(10);
            let cross =
                cross_correlation(client, exit, MAX_LAG, overlap).map_or(0.0, |(_, score)| score);
            let dtw = dtw_similarity(client, exit)?;
            pairs.push(PairScore {
                client: i,
                exit: j,
                scores: [pearson, cross, dtw],
            });
        }
    }
    Ok(pairs)
}

#[derive(Clone, Copy)]
enum Strategy {
    // Chaff at random times: a Poisson process conditioned on the number of
    // chaff packets, given as a percentage of the real packets.
    Random(usize),
    // One packet per slot of this many microseconds: a real packet if one is
    // waiting, chaff otherwise. Real packets wait for the next free slot.
    ConstantRate(u64),
    // Adaptive padding: chaff whenever the flow has been idle for a random
    // timeout in [min, max] microseconds.
    Adaptive(u64, u64),
}

impl Strategy {
    fn name(self) -> &'static str {
        match self {
            Self::Random(_) => "random",
            Self::ConstantRate(_) => "constant-rate",
            Self::Adaptive(..) => "adaptive",
        }
    }

    fn setting(self) -> String {
        match self {
            Self::Random(percent) => format!("{}pct", percent),
            Self::ConstantRate(interval) => format!("{}ms", interval / 1000),
            Self::Adaptive(min, max) => format!("{}-{}ms", min / 1000, max / 1000),
        }
    }

    // The padded packet times and the slot each real packet is sent in.
    fn apply(self, timestamps: &[u64], seed: u64) -> Result<(Vec<u64>, Vec<u64>), &'static str> {
        match self {
            Self::Random(percent) => Ok((
                random_padding(timestamps, timestamps.len() * percent / 100, seed)?,
                timestamps.to_vec(),
            )),
            Self::ConstantRate(interval) => {
                let delays = constant_rate_delays(timestamps, interval)?;
                let scheduled = timestamps.iter().zip(&delays).map(|(t, d)| t + d).collect();
                Ok((constant_rate_padding(timestamps, interval)?, scheduled))
            }
            Self::Adaptive(min, max) => Ok((
                adaptive_padding(timestamps, min, max, seed)?,
                timestamps.to_vec(),
            )),
        }
    }
}

const STRATEGIES: [Strategy; 16] = [
    Strategy::Random(10),
    Strategy::Random(25),
    Strategy::Random(50),
    Strategy::Random(100),
    Strategy::Random(200),
    Strategy::Random(400),
    Strategy::ConstantRate(500_000),
    Strategy::ConstantRate(200_000),
    Strategy::ConstantRate(100_000),
    Strategy::ConstantRate(50_000),
    Strategy::ConstantRate(20_000),
    Strategy::Adaptive(400_000, 800_000),
    Strategy::Adaptive(200_000, 400_000),
    Strategy::Adaptive(100_000, 200_000),
    Strategy::Adaptive(50_000, 100_000),
    Strategy::Adaptive(20_000, 40_000),
];

// Pads one client PCAP. Real packets keep their bytes (constant-rate moves
// them to their slot); every chaff packet is a copy of the client's first
// packet, a Tor cell to the guard, so it looks like real traffic on the wire.
// Returns (real packets, chaff packets, delays of the real packets in us).
fn pad_pcap(
    source: &Path,
    destination: &Path,
    strategy: Strategy,
    seed: u64,
) -> Result<(usize, usize, Vec<u64>), Box<dyn Error>> {
    let mut reader = PcapReader::new(BufReader::new(File::open(source)?))?;
    let header = reader.header();

    let mut packets: Vec<(u64, u32, Vec<u8>)> = Vec::new();
    while let Some(packet) = reader.next_packet() {
        let packet = packet?;
        packets.push((
            u64::try_from(packet.timestamp.as_micros())?,
            packet.orig_len,
            packet.data.into_owned(),
        ));
    }

    let timestamps: Vec<u64> = packets.iter().map(|p| p.0).collect();
    let (padded, scheduled) = strategy.apply(&timestamps, seed)?;

    if padded.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err("padded timestamps out of order".into());
    }

    let template = packets.first().ok_or("empty client capture")?;

    fs::create_dir_all(destination.parent().ok_or("no parent directory")?)?;
    let mut writer = PcapWriter::with_header(BufWriter::new(File::create(destination)?), header)?;

    // Walk the padded times; a time that is the next real packet's slot carries
    // that packet, any other time carries chaff.
    let mut next_real = 0;
    for &time in &padded {
        let (orig_len, data) = if next_real < scheduled.len() && scheduled[next_real] == time {
            next_real += 1;
            (packets[next_real - 1].1, &packets[next_real - 1].2)
        } else {
            (template.1, &template.2)
        };
        writer.write_packet(&PcapPacket::new(
            Duration::from_micros(time),
            orig_len,
            data,
        ))?;
    }

    if next_real != packets.len() {
        return Err(format!(
            "{}: only {} of {} real packets placed",
            source.display(),
            next_real,
            packets.len()
        )
        .into());
    }

    let delays = scheduled
        .iter()
        .zip(&timestamps)
        .map(|(s, t)| s - t)
        .collect();
    Ok((packets.len(), padded.len() - packets.len(), delays))
}

// Probability that a matching pair scores higher than a non-matching one
// (ties count half): the area under the ROC curve.
fn auc(pairs: &[PairScore], method: usize) -> f64 {
    let matching: Vec<f64> = pairs
        .iter()
        .filter(|p| p.is_matching())
        .map(|p| p.scores[method])
        .collect();
    let other: Vec<f64> = pairs
        .iter()
        .filter(|p| !p.is_matching())
        .map(|p| p.scores[method])
        .collect();

    let wins: f64 = matching
        .iter()
        .map(|m| {
            other
                .iter()
                .map(|o| {
                    if m > o {
                        1.0
                    } else if m == o {
                        0.5
                    } else {
                        0.0
                    }
                })
                .sum::<f64>()
        })
        .sum();

    wins / (matching.len() * other.len()) as f64
}

fn sessions(dir: &str) -> Result<Vec<PathBuf>, Box<dyn Error>> {
    let mut sessions: Vec<PathBuf> = fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|e| e.path()))
        .filter(|path| path.join("client.pcap").is_file() && path.join("exit.pcap").is_file())
        .collect();
    sessions.sort();
    Ok(sessions)
}

fn load_ipats(paths: &[PathBuf]) -> Result<Vec<Vec<u64>>, Box<dyn Error>> {
    paths
        .iter()
        .map(|path| Ok(calculate_ipats(&read_timestamps_from_file(path)?)?))
        .collect()
}

// Pads every captured client PCAP with every strategy, then evaluates the
// three methods on (padded client, original exit) pairs.
pub fn evaluate_capture_padding() -> Result<(), Box<dyn Error>> {
    let mut writer = csv::Writer::from_path("results/capture_padding_evaluation.csv")?;
    writer.write_record([
        "dataset",
        "strategy",
        "setting",
        "overhead_percent",
        "mean_added_latency_ms",
        "max_added_latency_ms",
        "method",
        "top1_accuracy",
        "auc",
    ])?;

    println!("\n=== Padding of the Captured Client PCAPs (Part 2) ===");
    println!("Padded client PCAPs against the unmodified exit PCAPs.");
    println!("Overhead = chaff packets / real packets; latency = delay added to real packets.");

    for (dataset, dir) in DATASETS {
        let sessions = sessions(dir)?;
        let exits = load_ipats(
            &sessions
                .iter()
                .map(|s| s.join("exit.pcap"))
                .collect::<Vec<_>>(),
        )?;
        let originals = load_ipats(
            &sessions
                .iter()
                .map(|s| s.join("client.pcap"))
                .collect::<Vec<_>>(),
        )?;

        println!("\n--- {} ({} sessions) ---", dataset, sessions.len());
        println!(
            "{:<14} {:>10} {:>9} {:>10}   {:>16} {:>16} {:>16}",
            "Strategy", "Setting", "Overhead", "Latency", "Pearson", "Cross-Corr.", "DTW"
        );
        println!(
            "{:<14} {:>10} {:>9} {:>10}   {:>16} {:>16} {:>16}",
            "", "", "", "mean ms", "top-1 / AUC", "top-1 / AUC", "top-1 / AUC"
        );

        let rows = std::iter::once(None).chain(STRATEGIES.iter().copied().map(Some));

        for strategy in rows {
            let (clients, overhead, mean_latency, max_latency, name, setting) = match strategy {
                None => (
                    originals.clone(),
                    0.0,
                    0.0,
                    0.0,
                    "none",
                    "baseline".to_string(),
                ),
                Some(strategy) => {
                    let mut real = 0;
                    let mut chaff = 0;
                    let mut delays = Vec::new();
                    let mut padded_paths = Vec::new();

                    for (i, session) in sessions.iter().enumerate() {
                        let padded_path = Path::new(PADDED_DIR)
                            .join(dataset)
                            .join(format!("{}-{}", strategy.name(), strategy.setting()))
                            .join(session.file_name().ok_or("bad session name")?)
                            .join("client.pcap");
                        let (r, c, d) = pad_pcap(
                            &session.join("client.pcap"),
                            &padded_path,
                            strategy,
                            7_000 + i as u64,
                        )?;
                        real += r;
                        chaff += c;
                        delays.extend(d);
                        padded_paths.push(padded_path);
                    }

                    let mean = delays.iter().sum::<u64>() as f64 / delays.len() as f64 / 1000.0;
                    let max = *delays.iter().max().unwrap_or(&0) as f64 / 1000.0;

                    (
                        load_ipats(&padded_paths)?,
                        100.0 * chaff as f64 / real as f64,
                        mean,
                        max,
                        strategy.name(),
                        strategy.setting(),
                    )
                }
            };

            let pairs = evaluate_pairs(&clients, &exits)?;
            let mut cells = Vec::new();

            for (method, method_name) in METHODS.iter().enumerate() {
                let top1 = top1_accuracy(&pairs, method);
                let area = auc(&pairs, method);
                cells.push(format!("{:>5.0}% / {:.2}", top1 * 100.0, area));
                writer.serialize((
                    dataset,
                    name,
                    &setting,
                    overhead,
                    mean_latency,
                    max_latency,
                    method_name,
                    top1,
                    area,
                ))?;
            }

            println!(
                "{:<14} {:>10} {:>8.0}% {:>10.1}   {:>16} {:>16} {:>16}",
                name, setting, overhead, mean_latency, cells[0], cells[1], cells[2]
            );
            let _ = max_latency;
        }
    }

    writer.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(client: usize, exit: usize, score: f64) -> PairScore {
        PairScore {
            client,
            exit,
            scores: [score; 3],
        }
    }

    #[test]
    fn test_auc() {
        let pairs = [
            pair(0, 0, 0.9),
            pair(0, 1, 0.1),
            pair(1, 0, 0.5),
            pair(1, 1, 0.5),
        ];
        // matching {0.9, 0.5} vs other {0.1, 0.5}: wins 1 + 1 + 1 + 0.5 = 3.5 of 4
        assert_eq!(auc(&pairs, 0), 3.5 / 4.0);
    }

    #[test]
    fn test_pad_pcap_keeps_real_packets() {
        let dir = std::env::temp_dir().join(format!("capture-padding-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let source = dir.join("client.pcap");

        let mut writer = PcapWriter::new(File::create(&source).unwrap()).unwrap();
        for (i, t) in [0u64, 100_000, 400_000, 1_000_000].iter().enumerate() {
            let data = [i as u8; 60];
            writer
                .write_packet(&PcapPacket::new(Duration::from_micros(*t), 60, &data))
                .unwrap();
        }
        drop(writer);

        for strategy in [
            Strategy::Random(100),
            Strategy::ConstantRate(150_000),
            Strategy::Adaptive(50_000, 80_000),
        ] {
            let destination = dir.join(format!("{}.pcap", strategy.name()));
            let (real, chaff, delays) = pad_pcap(&source, &destination, strategy, 1).unwrap();
            assert_eq!(real, 4);
            assert!(chaff > 0);
            assert_eq!(delays.len(), 4);

            let times = read_timestamps_from_file(&destination).unwrap();
            assert_eq!(times.len(), real + chaff);
            assert!(times.windows(2).all(|p| p[0] <= p[1]));
        }

        fs::remove_dir_all(&dir).unwrap();
    }
}
