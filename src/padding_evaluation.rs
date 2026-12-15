use crate::correlation::{correlation_at_lag, cross_correlation, dtw_similarity};

use crate::padding::{
    adaptive_padding, constant_rate_delays, constant_rate_padding, random_padding,
};

use crate::traffic::{calculate_ipats, generate_flow, simulate_network};

use std::error::Error;

const FLOW_COUNT: usize = 20;
const PACKET_COUNT: usize = 300;

const LATENCY: u64 = 40_000;
const MAX_JITTER: u64 = 2_000;

const MAX_LAG: i32 = 10;
const MIN_OVERLAP: usize = 250;

const METHODS: [(&str, f64); 3] = [
    ("Pearson", 0.30),
    ("Cross-Correlation", 0.30),
    ("DTW", 0.90),
];

// ============================================================
// Padding Strategies
// ============================================================

#[derive(Clone, Copy)]
enum Padding {
    None,
    Random(usize),
    ConstantRate(u64),
    Adaptive(u64, u64),
}

impl Padding {
    // Applies the selected padding strategy.
    fn apply(self, timestamps: &[u64], seed: u64) -> Result<Vec<u64>, &'static str> {
        match self {
            Self::None => Ok(timestamps.to_vec()),

            Self::Random(percent) => {
                random_padding(timestamps, timestamps.len() * percent / 100, seed)
            }

            Self::ConstantRate(interval) => constant_rate_padding(timestamps, interval),

            Self::Adaptive(min, max) => adaptive_padding(timestamps, min, max, seed),
        }
    }

    // Returns the additional delay of each original packet.
    fn delays(self, timestamps: &[u64]) -> Result<Vec<u64>, &'static str> {
        match self {
            Self::ConstantRate(interval) => constant_rate_delays(timestamps, interval),

            _ => Ok(vec![0; timestamps.len()]),
        }
    }
}

// ============================================================
// Evaluation Structures
// ============================================================

// Stores the scores of a synthetic client-exit pair.
struct PairScore {
    client: usize,
    exit: usize,
    scores: [Option<f64>; 3],
}

impl PairScore {
    fn is_matching(&self) -> bool {
        self.client == self.exit
    }
}

// Stores classification and identification metrics.
struct Metrics {
    tpr: f64,
    fpr: f64,
    top1: f64,
    coverage: f64,
}

// ============================================================
// Synthetic Flow Evaluation
// ============================================================

// Evaluates existing correlation methods on synthetic flow pairs.
fn evaluate_pairs(
    clients: &[Vec<u64>],
    exits: &[Vec<u64>],
) -> Result<Vec<PairScore>, &'static str> {
    clients
        .iter()
        .enumerate()
        .flat_map(|(i, client)| {
            exits
                .iter()
                .enumerate()
                .map(move |(j, exit)| (i, j, client, exit))
        })
        .map(|(i, j, client, exit)| {
            let pearson = correlation_at_lag(client, exit, 0, MIN_OVERLAP).ok();

            let cross = cross_correlation(client, exit, MAX_LAG, MIN_OVERLAP)
                .ok()
                .map(|(_, score)| score);

            let dtw = dtw_similarity(client, exit)?;

            Ok(PairScore {
                client: i,
                exit: j,
                scores: [pearson, cross, Some(dtw)],
            })
        })
        .collect()
}

// ============================================================
// Classification Metrics
// ============================================================

// Computes classification metrics, including undefined scores.
fn calculate_metrics(pairs: &[PairScore], method: usize, threshold: f64) -> Metrics {
    let positives = pairs.iter().filter(|pair| pair.is_matching()).count();

    let negatives = pairs.len() - positives;

    let predicted_positive =
        |pair: &PairScore| pair.scores[method].is_some_and(|score| score >= threshold);

    let tp = pairs
        .iter()
        .filter(|pair| pair.is_matching() && predicted_positive(pair))
        .count();

    let fp = pairs
        .iter()
        .filter(|pair| !pair.is_matching() && predicted_positive(pair))
        .count();

    let valid = pairs
        .iter()
        .filter(|pair| pair.scores[method].is_some())
        .count();

    let correct = pairs
        .iter()
        .filter(|pair| pair.is_matching())
        .filter(|pair| {
            pair.scores[method].is_some_and(|score| {
                pairs
                    .iter()
                    .filter(|other| other.client == pair.client && !other.is_matching())
                    .all(|other| other.scores[method].is_none_or(|value| score > value))
            })
        })
        .count();

    Metrics {
        tpr: tp as f64 / positives as f64,
        fpr: fp as f64 / negatives as f64,
        top1: correct as f64 / positives as f64,
        coverage: valid as f64 / pairs.len() as f64,
    }
}

// ============================================================
// Latency Metrics
// ============================================================

// Calculates mean and maximum added latency in milliseconds.
fn latency_metrics(delays: &[u64]) -> (f64, f64) {
    if delays.is_empty() {
        return (0.0, 0.0);
    }

    let total: u128 = delays.iter().map(|&delay| u128::from(delay)).sum();

    let mean = total as f64 / delays.len() as f64;

    let maximum = delays.iter().copied().max().unwrap_or(0);

    (mean / 1000.0, maximum as f64 / 1000.0)
}

// ============================================================
// Traffic Padding Evaluation
// ============================================================

// Evaluates padding on synthetic traffic and exports the results.
pub fn evaluate_padding() -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all("results")?;

    // Generates reproducible synthetic traffic flows.
    let original: Vec<Vec<u64>> = (0..FLOW_COUNT)
        .map(|id| generate_flow(PACKET_COUNT, 1_000 + id as u64))
        .collect();

    // Exit traffic remains unchanged in this synthetic model.
    let exits = original
        .iter()
        .enumerate()
        .map(|(id, flow)| {
            simulate_network(flow, LATENCY, MAX_JITTER, 2_000 + id as u64)
                .and_then(|observed| calculate_ipats(&observed))
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Defines the experimental configurations.
    let settings = [
        ("Baseline", "None", Padding::None),
        ("Random", "25%", Padding::Random(25)),
        ("Random", "50%", Padding::Random(50)),
        ("Random", "100%", Padding::Random(100)),
        ("Constant-Rate", "40ms", Padding::ConstantRate(40_000)),
        ("Constant-Rate", "30ms", Padding::ConstantRate(30_000)),
        ("Constant-Rate", "20ms", Padding::ConstantRate(20_000)),
        ("Adaptive", "50-80ms", Padding::Adaptive(50_000, 80_000)),
        ("Adaptive", "30-50ms", Padding::Adaptive(30_000, 50_000)),
        ("Adaptive", "15-30ms", Padding::Adaptive(15_000, 30_000)),
    ];

    // Creates the CSV containing the aggregated metrics.
    let mut writer = csv::Writer::from_path("results/padding_evaluation.csv")?;

    writer.write_record([
        "strategy",
        "configuration",
        "method",
        "overhead_percent",
        "mean_added_latency_ms",
        "max_added_latency_ms",
        "threshold",
        "tpr",
        "fpr",
        "top1_accuracy",
        "coverage",
    ])?;

    // Creates the CSV containing individual synthetic scores.
    let mut raw_writer = csv::Writer::from_path("results/padding_scores.csv")?;

    raw_writer.write_record([
        "strategy",
        "configuration",
        "client",
        "exit",
        "matching",
        "pearson",
        "cross_correlation",
        "dtw",
    ])?;

    let original_count: usize = original.iter().map(Vec::len).sum();

    println!("\n=== Traffic Padding Evaluation ===");

    settings.iter().try_for_each(
        |&(strategy, configuration, padding)| -> Result<(), Box<dyn Error>> {
            // Applies padding to synthetic client flows.
            let padded = original
                .iter()
                .enumerate()
                .map(|(id, flow)| padding.apply(flow, 3_000 + id as u64))
                .collect::<Result<Vec<_>, _>>()?;

            // Calculates the packet overhead.
            let padded_count: usize = padded.iter().map(Vec::len).sum();

            let dummy_count = padded_count - original_count;

            let overhead = 100.0 * dummy_count as f64 / original_count as f64;

            // Calculates additional delays of original packets.
            let delays = original
                .iter()
                .map(|flow| padding.delays(flow))
                .collect::<Result<Vec<_>, _>>()?
                .into_iter()
                .flatten()
                .collect::<Vec<_>>();

            let (mean_latency, max_latency) = latency_metrics(&delays);

            // Extracts inter-packet arrival times.
            let clients = padded
                .iter()
                .map(|flow| calculate_ipats(flow))
                .collect::<Result<Vec<_>, _>>()?;

            let pairs = evaluate_pairs(&clients, &exits)?;

            // Prints the configuration and its costs.
            println!(
                "\nStrategy: {} | Configuration: {}",
                strategy, configuration
            );

            println!("Dummy packets: {}", dummy_count);
            println!("Overhead: {:.2}%", overhead);

            println!("Mean added latency: {:.2} ms", mean_latency);

            println!("Max added latency: {:.2} ms", max_latency);

            // Exports individual synthetic scores.
            pairs.iter().try_for_each(|pair| {
                raw_writer.serialize((
                    strategy,
                    configuration,
                    pair.client,
                    pair.exit,
                    pair.is_matching(),
                    pair.scores[0],
                    pair.scores[1],
                    pair.scores[2],
                ))
            })?;

            // Calculates and exports aggregated metrics.
            METHODS
                .iter()
                .enumerate()
                .try_for_each(|(index, &(method, threshold))| {
                    let metrics = calculate_metrics(&pairs, index, threshold);

                    println!(
                        "{} | TPR: {:.2}% | FPR: {:.2}% \
                             | Top-1: {:.2}% | Coverage: {:.2}%",
                        method,
                        metrics.tpr * 100.0,
                        metrics.fpr * 100.0,
                        metrics.top1 * 100.0,
                        metrics.coverage * 100.0,
                    );

                    writer.serialize((
                        strategy,
                        configuration,
                        method,
                        overhead,
                        mean_latency,
                        max_latency,
                        threshold,
                        metrics.tpr,
                        metrics.fpr,
                        metrics.top1,
                        metrics.coverage,
                    ))
                })?;

            Ok(())
        },
    )?;

    writer.flush()?;
    raw_writer.flush()?;

    Ok(())
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn pair(client: usize, exit: usize, score: Option<f64>) -> PairScore {
        PairScore {
            client,
            exit,
            scores: [score; 3],
        }
    }

    // --------------------------------------------------------
    // Classification Metrics Tests
    // --------------------------------------------------------

    #[test]
    fn test_perfect_classification() {
        let pairs = [
            pair(0, 0, Some(0.95)),
            pair(0, 1, Some(0.10)),
            pair(1, 0, Some(0.20)),
            pair(1, 1, Some(0.90)),
        ];

        let metrics = calculate_metrics(&pairs, 0, 0.5);

        assert_eq!(metrics.tpr, 1.0);
        assert_eq!(metrics.fpr, 0.0);
        assert_eq!(metrics.top1, 1.0);
        assert_eq!(metrics.coverage, 1.0);
    }

    #[test]
    fn test_undefined_scores() {
        let pairs = [pair(0, 0, None), pair(0, 1, None)];

        let metrics = calculate_metrics(&pairs, 0, 0.5);

        assert_eq!(metrics.tpr, 0.0);
        assert_eq!(metrics.fpr, 0.0);
        assert_eq!(metrics.top1, 0.0);
        assert_eq!(metrics.coverage, 0.0);
    }

    #[test]
    fn test_matching_tie() {
        let pairs = [pair(0, 0, Some(0.90)), pair(0, 1, Some(0.90))];

        let metrics = calculate_metrics(&pairs, 0, 0.5);

        assert_eq!(metrics.tpr, 1.0);
        assert_eq!(metrics.fpr, 1.0);
        assert_eq!(metrics.top1, 0.0);
        assert_eq!(metrics.coverage, 1.0);
    }

    // --------------------------------------------------------
    // Latency Metrics Tests
    // --------------------------------------------------------

    #[test]
    fn test_latency_metrics() {
        let delays = [0, 10_000, 20_000, 20_000];

        assert_eq!(latency_metrics(&delays), (12.5, 20.0));
    }

    #[test]
    fn test_empty_latency_metrics() {
        assert_eq!(latency_metrics(&[]), (0.0, 0.0));
    }

    #[test]
    fn test_non_delaying_padding() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let strategies = [
            Padding::None,
            Padding::Random(50),
            Padding::Adaptive(10_000, 20_000),
        ];

        strategies.iter().for_each(|&padding| {
            assert_eq!(padding.delays(&timestamps), Ok(vec![0; 4]));
        });
    }

    // --------------------------------------------------------
    // Synthetic PCAP Export
    // --------------------------------------------------------

    #[test]
    #[ignore = "Generates synthetic PCAP files on demand"]
    fn export_synthetic_padding_pcaps() {
        use crate::pcap::{read_timestamps_from_file, write_padded_synthetic_pcap};

        use pcap_file::DataLink;

        use pcap_file::pcap::{PcapHeader, PcapPacket, PcapReader, PcapWriter};

        use std::fs::File;
        use std::path::Path;
        use std::time::Duration;

        let output = Path::new("results/padding_pcaps/synthetic");

        std::fs::create_dir_all(output).unwrap();

        // Generates the original synthetic traffic.
        let original = generate_flow(PACKET_COUNT, 1_000);

        // Creates the original synthetic capture.
        let header = PcapHeader {
            datalink: DataLink::from(147u32),
            ..PcapHeader::default()
        };

        let mut writer = PcapWriter::with_header(Vec::new(), header).unwrap();

        // Assigns a unique identifier to each synthetic record.
        original.iter().enumerate().for_each(|(id, &timestamp)| {
            let mut payload = [0u8; 64];

            payload[0] = 1;

            payload[1..9].copy_from_slice(&(id as u64).to_le_bytes());

            let packet = PcapPacket::new(Duration::from_micros(timestamp), 64, &payload);

            writer.write_packet(&packet).unwrap();
        });

        let source = writer.into_writer();

        // Defines the padding configurations to export.
        let settings = [
            ("baseline", Padding::None),
            ("random_25", Padding::Random(25)),
            ("random_50", Padding::Random(50)),
            ("random_100", Padding::Random(100)),
            ("constant_40ms", Padding::ConstantRate(40_000)),
            ("constant_30ms", Padding::ConstantRate(30_000)),
            ("constant_20ms", Padding::ConstantRate(20_000)),
            ("adaptive_50_80ms", Padding::Adaptive(50_000, 80_000)),
            ("adaptive_30_50ms", Padding::Adaptive(30_000, 50_000)),
            ("adaptive_15_30ms", Padding::Adaptive(15_000, 30_000)),
        ];

        settings.iter().for_each(|&(name, padding)| {
            // Applies the selected padding strategy.
            let padded = padding.apply(&original, 3_000).unwrap();

            // Calculates the transmission delay of original records.
            let delays = padding.delays(&original).unwrap();

            // Computes the scheduled timestamps.
            let scheduled: Vec<u64> = original
                .iter()
                .zip(&delays)
                .map(|(&timestamp, &delay)| timestamp.checked_add(delay).unwrap())
                .collect();

            // Creates the padded synthetic capture.
            let path = output.join(format!("{name}.pcap"));

            let file = File::create(&path).unwrap();

            write_padded_synthetic_pcap(source.as_slice(), file, &scheduled, &padded).unwrap();

            // Verifies the exported timestamps.
            let restored = read_timestamps_from_file(&path).unwrap();

            assert_eq!(restored, padded);

            // Reads the exported capture to verify its contents.
            let mut reader = PcapReader::new(File::open(&path).unwrap()).unwrap();

            let mut original_ids = Vec::new();

            let mut dummy_count = 0;

            while let Some(packet) = reader.next_packet() {
                let packet = packet.unwrap();

                match packet.data[0] {
                    1 => {
                        let id = u64::from_le_bytes(packet.data[1..9].try_into().unwrap());

                        original_ids.push(id);
                    }

                    0 => dummy_count += 1,

                    _ => panic!("Invalid synthetic record"),
                }
            }

            // Verifies that every original record is preserved
            // exactly once and in the original order.
            assert_eq!(original_ids, (0..original.len() as u64).collect::<Vec<_>>());

            // Verifies the number of inserted dummy records.
            assert_eq!(dummy_count, padded.len() - original.len());

            println!(
                "{} | Originals: {} | Dummies: {} \
                 | Total: {} | Verified",
                name,
                original_ids.len(),
                dummy_count,
                restored.len()
            );
        });
    }
}
