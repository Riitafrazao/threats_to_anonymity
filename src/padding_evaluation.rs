use crate::correlation::{correlation_at_lag, cross_correlation, dtw_similarity};

use crate::padding::{adaptive_padding, constant_rate_padding, random_padding};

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

// Represents the available padding strategies.
#[derive(Clone, Copy)]
enum Padding {
    None,
    Random(usize),
    ConstantRate(u64),
    Adaptive(u64, u64),
}

impl Padding {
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
}

// Stores the correlation scores of a client-exit pair.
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

// Evaluates all three methods for every client-exit pair.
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

// Evaluates padding effectiveness and exports the results.
pub fn evaluate_padding() -> Result<(), Box<dyn Error>> {
    std::fs::create_dir_all("results")?;

    let original: Vec<Vec<u64>> = (0..FLOW_COUNT)
        .map(|id| generate_flow(PACKET_COUNT, 1_000 + id as u64))
        .collect();

    // Exit traffic remains unchanged by client-side padding.
    let exits = original
        .iter()
        .enumerate()
        .map(|(id, flow)| {
            simulate_network(flow, LATENCY, MAX_JITTER, 2_000 + id as u64)
                .and_then(|observed| calculate_ipats(&observed))
        })
        .collect::<Result<Vec<_>, _>>()?;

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

    let mut writer = csv::Writer::from_path("results/padding_evaluation.csv")?;

    writer.write_record([
        "strategy",
        "configuration",
        "method",
        "overhead_percent",
        "threshold",
        "tpr",
        "fpr",
        "top1_accuracy",
        "coverage",
    ])?;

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
            let padded = original
                .iter()
                .enumerate()
                .map(|(id, flow)| padding.apply(flow, 3_000 + id as u64))
                .collect::<Result<Vec<_>, _>>()?;

            let padded_count: usize = padded.iter().map(Vec::len).sum();

            let dummy_count = padded_count - original_count;

            let overhead = 100.0 * dummy_count as f64 / original_count as f64;

            let clients = padded
                .iter()
                .map(|flow| calculate_ipats(flow))
                .collect::<Result<Vec<_>, _>>()?;

            let pairs = evaluate_pairs(&clients, &exits)?;

            println!(
                "\nStrategy: {} | Configuration: {}",
                strategy, configuration
            );

            println!("Dummy packets: {}", dummy_count);
            println!("Overhead: {:.2}%", overhead);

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
}
