use crate::correlation::{cross_correlation, dtw_similarity, pearson_correlation};
use crate::dataset::load_captured_flows;
use crate::traffic::{calculate_ipats, generate_flow, simulate_network};
use std::path::Path;

const PACKET_COUNT: usize = 1_000;
const LATENCY: u64 = 40_000;
const MAX_JITTER: u64 = 2_000;

const MAX_LAG: i32 = 10;
const MIN_OVERLAP: usize = 900;

// Evaluates Pearson correlation using synthetic traffic.
pub fn evaluate_pearson() -> Result<(), &'static str> {
    let flow_a = generate_flow(PACKET_COUNT, 42);

    let flow_b = simulate_network(&flow_a, LATENCY, MAX_JITTER, 43)?;

    let flow_c = generate_flow(PACKET_COUNT, 44);

    let ipats_a = calculate_ipats(&flow_a)?;
    let ipats_b = calculate_ipats(&flow_b)?;
    let ipats_c = calculate_ipats(&flow_c)?;

    let related = pearson_correlation(&ipats_a, &ipats_b)?;
    let independent = pearson_correlation(&ipats_a, &ipats_c)?;

    println!("Pearson Correlation Experiment");
    println!("Packets per flow: {}", PACKET_COUNT);
    println!("Latency: {} us", LATENCY);
    println!("Maximum jitter: {} us", MAX_JITTER);

    println!("Related flows: {:.6}", related);
    println!("Independent flows: {:.6}", independent);

    Ok(())
}

// Compares Pearson and cross-correlation under different conditions.
pub fn evaluate_cross_correlation() -> Result<(), &'static str> {
    let flow_a = generate_flow(PACKET_COUNT, 42);

    let flow_b = simulate_network(&flow_a, LATENCY, MAX_JITTER, 43)?;

    let flow_c = generate_flow(PACKET_COUNT, 44);

    let ipats_a = calculate_ipats(&flow_a)?;
    let ipats_b = calculate_ipats(&flow_b)?;
    let ipats_c = calculate_ipats(&flow_c)?;

    // Introduces an artificial shift of one position.
    let shifted: Vec<u64> = std::iter::once(75_000)
        .chain(ipats_b.iter().copied())
        .take(ipats_b.len())
        .collect();

    let scenarios = [
        ("Related", ipats_b.as_slice()),
        ("Shifted", shifted.as_slice()),
        ("Independent", ipats_c.as_slice()),
    ];

    println!("\n Cross-Correlation Experiment");
    println!("Maximum lag: {}", MAX_LAG);
    println!("Minimum overlap: {}", MIN_OVERLAP);

    scenarios.iter().try_for_each(|&(name, ipats)| {
        let pearson = pearson_correlation(&ipats_a, ipats)?;

        let (lag, cross) = cross_correlation(&ipats_a, ipats, MAX_LAG, MIN_OVERLAP)?;

        println!("\nScenario: {}", name);
        println!("Pearson:           {:.6}", pearson);
        println!("Cross-Correlation: {:.6}", cross);
        println!("Best lag:          {}", lag);

        Ok(())
    })
}

// Compares three similarity methods under controlled traffic conditions.
pub fn evaluate_correlation_methods() -> Result<(), &'static str> {
    let flow_a = generate_flow(PACKET_COUNT, 42);
    let flow_b = simulate_network(&flow_a, LATENCY, MAX_JITTER, 43)?;
    let flow_c = generate_flow(PACKET_COUNT, 44);

    let ipats_a = calculate_ipats(&flow_a)?;
    let ipats_b = calculate_ipats(&flow_b)?;
    let ipats_c = calculate_ipats(&flow_c)?;

    // Introduces a global shift.
    let shifted: Vec<u64> = std::iter::once(75_000)
        .chain(ipats_b.iter().copied())
        .take(ipats_b.len())
        .collect();

    // Introduces a local misalignment.
    let midpoint = ipats_b.len() / 2;

    let misaligned: Vec<u64> = ipats_b[..midpoint]
        .iter()
        .copied()
        .chain(std::iter::once(ipats_b[midpoint]))
        .chain(ipats_b[midpoint..].iter().copied())
        .take(ipats_b.len())
        .collect();

    let scenarios = [
        ("Related", ipats_b.as_slice()),
        ("Global shift", shifted.as_slice()),
        ("Local misalignment", misaligned.as_slice()),
        ("Independent", ipats_c.as_slice()),
    ];

    println!("\n=== Correlation Methods Comparison ===");

    scenarios.iter().try_for_each(|&(name, ipats)| {
        let pearson = pearson_correlation(&ipats_a, ipats)?;

        let (lag, cross) = cross_correlation(&ipats_a, ipats, MAX_LAG, MIN_OVERLAP)?;

        let dtw = dtw_similarity(&ipats_a, ipats)?;

        println!("\nScenario: {}", name);
        println!("Pearson:           {:.6}", pearson);
        println!("Cross-Correlation: {:.6}", cross);
        println!("DTW Similarity:    {:.6}", dtw);
        println!("Best lag:          {}", lag);

        Ok(())
    })
}
const FLOW_COUNT: usize = 20;

pub(crate) const METHODS: [&str; 3] = ["Pearson", "Cross-Correlation", "DTW"];

// Stores the scores obtained for a client-exit pair.
pub(crate) struct PairScore {
    pub(crate) client: usize,
    pub(crate) exit: usize,
    pub(crate) scores: [f64; 3],
}

impl PairScore {
    pub(crate) fn is_matching(&self) -> bool {
        self.client == self.exit
    }
}

// Cross-correlation requires 90% of the shorter flow to overlap: 900 IPATs
// for the 999-IPAT synthetic flows, as MIN_OVERLAP.
fn min_overlap(x: &[u64], y: &[u64]) -> usize {
    (x.len().min(y.len()) * 9).div_ceil(10)
}

// Compares every client against every exit.
pub(crate) fn evaluate_pairs(
    clients: &[Vec<u64>],
    exits: &[Vec<u64>],
) -> Result<Vec<PairScore>, &'static str> {
    (0..clients.len())
        .flat_map(|i| (0..exits.len()).map(move |j| (i, j)))
        .map(|(i, j)| {
            // Real flows differ in length: Pearson compares the common prefix.
            let shorter = clients[i].len().min(exits[j].len());

            let pearson = pearson_correlation(&clients[i][..shorter], &exits[j][..shorter])?;

            let (_, cross) = cross_correlation(
                &clients[i],
                &exits[j],
                MAX_LAG,
                min_overlap(&clients[i], &exits[j]),
            )?;

            let dtw = dtw_similarity(&clients[i], &exits[j])?;

            Ok(PairScore {
                client: i,
                exit: j,
                scores: [pearson, cross, dtw],
            })
        })
        .collect()
}

// Computes true and false positive rates at a given threshold.
fn classification_rates(pairs: &[PairScore], method: usize, threshold: f64) -> (f64, f64) {
    let (tp, fp, tn, fn_count) = pairs
        .iter()
        .fold((0, 0, 0, 0), |(tp, fp, tn, fn_count), pair| {
            let predicted = pair.scores[method] >= threshold;

            match (pair.is_matching(), predicted) {
                (true, true) => (tp + 1, fp, tn, fn_count),
                (false, true) => (tp, fp + 1, tn, fn_count),
                (false, false) => (tp, fp, tn + 1, fn_count),
                (true, false) => (tp, fp, tn, fn_count + 1),
            }
        });

    let tpr = tp as f64 / (tp + fn_count) as f64;
    let fpr = fp as f64 / (fp + tn) as f64;

    (tpr, fpr)
}

// Measures how often the true exit receives the unique highest score.
pub(crate) fn top1_accuracy(pairs: &[PairScore], method: usize) -> f64 {
    let matching = pairs.iter().filter(|pair| pair.is_matching());

    let total = matching.clone().count();

    let correct = matching
        .filter(|pair| {
            pairs
                .iter()
                .filter(|other| other.client == pair.client && !other.is_matching())
                .all(|other| pair.scores[method] > other.scores[method])
        })
        .count();

    correct as f64 / total as f64
}

// How the decision thresholds of a dataset are chosen.
#[derive(Clone, Copy)]
enum Thresholds {
    // Fixed values suited to the score ranges of the synthetic flows.
    Fixed,
    // The 10th to 90th percentiles of the observed scores, for real traces
    // whose score range is not known in advance.
    Percentiles,
}

fn fixed_thresholds(method: usize) -> Vec<f64> {
    match method {
        2 => vec![0.80, 0.85, 0.90, 0.95, 0.98],
        _ => vec![0.10, 0.30, 0.50, 0.70, 0.90],
    }
}

// Returns the 10th, 30th, 50th, 70th and 90th percentiles of a method's scores.
fn score_percentiles(pairs: &[PairScore], method: usize) -> Vec<f64> {
    let mut scores: Vec<f64> = pairs.iter().map(|pair| pair.scores[method]).collect();

    scores.sort_by(f64::total_cmp);

    [0.1, 0.3, 0.5, 0.7, 0.9]
        .iter()
        .map(|q| scores[((scores.len() - 1) as f64 * q).round() as usize])
        .collect()
}

// Evaluates a dataset and exports individual correlation scores.
fn report_dataset(
    name: &str,
    path: &str,
    clients: &[Vec<u64>],
    exits: &[Vec<u64>],
    thresholds: Thresholds,
) -> Result<(), Box<dyn std::error::Error>> {
    let pairs = evaluate_pairs(clients, exits)?;

    let mut writer = csv::Writer::from_path(path)?;

    writer.write_record([
        "client",
        "exit",
        "matching",
        "pearson",
        "cross_correlation",
        "dtw",
    ])?;

    pairs.iter().try_for_each(|pair| {
        writer.serialize((
            pair.client,
            pair.exit,
            pair.is_matching(),
            pair.scores[0],
            pair.scores[1],
            pair.scores[2],
        ))
    })?;

    writer.flush()?;

    println!("\n=== {} ===", name);
    println!("Total pairs: {}", pairs.len());

    METHODS.iter().enumerate().for_each(|(index, method)| {
        let accuracy = top1_accuracy(&pairs, index);

        println!("\nMethod: {}", method);
        println!("Top-1 Accuracy: {:.2}%", accuracy * 100.0);

        let (values, precision) = match thresholds {
            Thresholds::Fixed => (fixed_thresholds(index), 2),
            Thresholds::Percentiles => (score_percentiles(&pairs, index), 4),
        };

        values.iter().for_each(|&threshold| {
            let (tpr, fpr) = classification_rates(&pairs, index, threshold);

            println!(
                "Threshold: {:.*} | TPR: {:.2}% | FPR: {:.2}%",
                precision,
                threshold,
                tpr * 100.0,
                fpr * 100.0
            );
        });
    });

    Ok(())
}

// Evaluates multiple synthetic client and exit flows.
pub fn evaluate_multiple_flows() -> Result<(), Box<dyn std::error::Error>> {
    let client_timestamps: Vec<Vec<u64>> = (0..FLOW_COUNT)
        .map(|id| generate_flow(PACKET_COUNT, 1_000 + id as u64))
        .collect();

    let clients = client_timestamps
        .iter()
        .map(|flow| calculate_ipats(flow))
        .collect::<Result<Vec<_>, _>>()?;

    let exits = client_timestamps
        .iter()
        .enumerate()
        .map(|(id, flow)| {
            simulate_network(flow, LATENCY, MAX_JITTER, 2_000 + id as u64)
                .and_then(|observed| calculate_ipats(&observed))
        })
        .collect::<Result<Vec<_>, _>>()?;

    // Introduces local misalignment into every exit flow.
    let misaligned_exits: Vec<Vec<u64>> = exits
        .iter()
        .map(|ipats| {
            let midpoint = ipats.len() / 2;

            ipats[..midpoint]
                .iter()
                .copied()
                .chain(std::iter::once(ipats[midpoint]))
                .chain(ipats[midpoint..].iter().copied())
                .take(ipats.len())
                .collect()
        })
        .collect();

    report_dataset(
        "Aligned Flows",
        "results/aligned_scores.csv",
        &clients,
        &exits,
        Thresholds::Fixed,
    )?;

    report_dataset(
        "Locally Misaligned Flows",
        "results/misaligned_scores.csv",
        &clients,
        &misaligned_exits,
        Thresholds::Fixed,
    )?;

    Ok(())
}

// A set of client/exit captures from one of the Tor networks.
pub struct Capture {
    pub label: &'static str,
    pub dir: &'static str,
    pub scores: &'static str,
}

pub const DOCKER: Capture = Capture {
    label: "Docker",
    dir: "data/pcaps/docker",
    scores: "results/docker_scores.csv",
};

pub const SHADOW: Capture = Capture {
    label: "Shadow",
    dir: "data/pcaps/shadow",
    scores: "results/shadow_scores.csv",
};

pub const SHADOW_MARKOV: Capture = Capture {
    label: "Shadow Markov",
    dir: "data/pcaps/shadow-markov",
    scores: "results/shadow_markov_scores.csv",
};

pub const TORNET: Capture = Capture {
    label: "Tornettools 1%",
    dir: "data/pcaps/tornet",
    scores: "results/tornet_scores.csv",
};

pub const TORNET_MARKOV: Capture = Capture {
    label: "Tornettools 1% Markov",
    dir: "data/pcaps/tornet-markov",
    scores: "results/tornet_markov_scores.csv",
};

// Evaluates the captured flows: each session's client trace against every
// session's exit trace.
pub fn evaluate_captured_flows(capture: &Capture) -> Result<(), Box<dyn std::error::Error>> {
    let flows = load_captured_flows(Path::new(capture.dir))?;

    println!(
        "\n=== {} Tor Network Captures ({}) ===",
        capture.label, capture.dir
    );

    flows.iter().for_each(|flow| {
        println!(
            "{}: {} client IPATs, {} exit IPATs",
            flow.session,
            flow.client.len(),
            flow.exit.len()
        );
    });

    let clients: Vec<Vec<u64>> = flows.iter().map(|flow| flow.client.clone()).collect();
    let exits: Vec<Vec<u64>> = flows.iter().map(|flow| flow.exit.clone()).collect();

    report_dataset(
        &format!("{} Tor Network Sessions", capture.label),
        capture.scores,
        &clients,
        &exits,
        Thresholds::Percentiles,
    )
}

// Compares the three methods session by session on captured traffic: each
// client against its own exit and against every other session's exit. This is
// the real-traffic counterpart of the synthetic related/independent
// experiments.
pub fn evaluate_captured_sessions(capture: &Capture) -> Result<(), Box<dyn std::error::Error>> {
    let flows = load_captured_flows(Path::new(capture.dir))?;

    let clients: Vec<Vec<u64>> = flows.iter().map(|flow| flow.client.clone()).collect();
    let exits: Vec<Vec<u64>> = flows.iter().map(|flow| flow.exit.clone()).collect();

    let pairs = evaluate_pairs(&clients, &exits)?;

    println!(
        "\n=== {} Sessions: True Exit vs Other Exits ===",
        capture.label
    );
    println!("Score of the client's own exit / mean score of the other exits,");
    println!(
        "and the rank of the own exit among all {} exits.",
        exits.len()
    );
    println!(
        "\n{:<12} {:>24} {:>32} {:>24}",
        "Session", "Pearson", "Cross-Correlation (lag)", "DTW"
    );

    let mut ranks = [0usize; 3];

    flows.iter().enumerate().try_for_each(|(i, flow)| {
        let own: Vec<&PairScore> = pairs.iter().filter(|p| p.client == i).collect();

        let columns: Vec<(f64, f64, usize)> = (0..METHODS.len())
            .map(|method| {
                let matching = own
                    .iter()
                    .find(|p| p.is_matching())
                    .map(|p| p.scores[method])
                    .unwrap_or(f64::NAN);

                let others: Vec<f64> = own
                    .iter()
                    .filter(|p| !p.is_matching())
                    .map(|p| p.scores[method])
                    .collect();

                let rank = 1 + others.iter().filter(|&&score| score > matching).count();

                (matching, others.iter().sum::<f64>() / others.len() as f64, rank)
            })
            .collect();

        let (lag, _) = cross_correlation(
            &clients[i],
            &exits[i],
            MAX_LAG,
            min_overlap(&clients[i], &exits[i]),
        )?;

        columns
            .iter()
            .enumerate()
            .for_each(|(method, &(_, _, rank))| ranks[method] += (rank == 1) as usize);

        let [p, c, d] = [columns[0], columns[1], columns[2]];

        println!(
            "{:<12} {:>7.4} / {:>7.4}  #{:<2} {:>7.4} ({:>3}) / {:>7.4}  #{:<2} {:>7.4} / {:>7.4}  #{:<2}",
            flow.session, p.0, p.1, p.2, c.0, lag, c.1, c.2, d.0, d.1, d.2
        );

        Ok::<(), &'static str>(())
    })?;

    println!();

    METHODS.iter().enumerate().for_each(|(method, name)| {
        let mean = |matching: bool| {
            let scores: Vec<f64> = pairs
                .iter()
                .filter(|p| p.is_matching() == matching)
                .map(|p| p.scores[method])
                .collect();

            scores.iter().sum::<f64>() / scores.len() as f64
        };

        println!(
            "{:<18} mean own exit {:>7.4} | mean other exits {:>7.4} | own exit ranked first in {}/{} sessions",
            name,
            mean(true),
            mean(false),
            ranks[method],
            flows.len()
        );
    });

    Ok(())
}

// The main run of a capture set and its repetitions with other seeds
// (<seeds_dir>/seed-N), in seed order.
fn seed_runs(
    main: &str,
    seeds_dir: &str,
) -> Result<Vec<(String, String)>, Box<dyn std::error::Error>> {
    let mut runs: Vec<(u32, String)> = match std::fs::read_dir(seeds_dir) {
        Ok(entries) => entries
            .filter_map(|entry| entry.ok())
            .filter_map(|entry| {
                let name = entry.file_name().to_string_lossy().into_owned();
                let seed = name.strip_prefix("seed-")?.parse().ok()?;
                Some((seed, entry.path().to_string_lossy().into_owned()))
            })
            .collect(),
        Err(_) => Vec::new(),
    };

    runs.sort();

    Ok(std::iter::once(("1".to_string(), main.to_string()))
        .chain(runs.into_iter().map(|(seed, dir)| (seed.to_string(), dir)))
        .collect())
}

// How much the attack's success varies between runs of the same experiment
// with different seeds: top-1 accuracy of each method per seed, then the mean
// and sample standard deviation over the seeds.
pub fn evaluate_seed_variability(
    label: &str,
    main: &str,
    seeds_dir: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    let runs = seed_runs(main, seeds_dir)?;

    println!("\n=== {}: Variability over {} Seeds ===", label, runs.len());
    println!("Top-1 accuracy (own exit ranked first) per seed.");
    println!(
        "\n{:<8} {:>8} {:>20} {:>20} {:>20}",
        "Seed", "Clients", METHODS[0], METHODS[1], METHODS[2]
    );

    let mut accuracies: [Vec<f64>; 3] = Default::default();

    for (seed, dir) in &runs {
        let flows = load_captured_flows(Path::new(dir))?;
        let clients: Vec<Vec<u64>> = flows.iter().map(|flow| flow.client.clone()).collect();
        let exits: Vec<Vec<u64>> = flows.iter().map(|flow| flow.exit.clone()).collect();
        let pairs = evaluate_pairs(&clients, &exits)?;

        let row: Vec<String> = (0..METHODS.len())
            .map(|method| {
                let accuracy = top1_accuracy(&pairs, method);
                accuracies[method].push(accuracy);
                format!(
                    "{:.0}/{} ({:.0}%)",
                    accuracy * flows.len() as f64,
                    flows.len(),
                    accuracy * 100.0
                )
            })
            .collect();

        println!(
            "{:<8} {:>8} {:>20} {:>20} {:>20}",
            seed,
            flows.len(),
            row[0],
            row[1],
            row[2]
        );
    }

    let summary: Vec<String> = accuracies
        .iter()
        .map(|values| {
            let n = values.len() as f64;
            let mean = values.iter().sum::<f64>() / n;
            let variance =
                values.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / (n - 1.0).max(1.0);
            format!("{:.1}% ± {:.1}", mean * 100.0, variance.sqrt() * 100.0)
        })
        .collect();

    println!(
        "{:<8} {:>8} {:>20} {:>20} {:>20}",
        "mean±sd", "", summary[0], summary[1], summary[2]
    );

    Ok(())
}
