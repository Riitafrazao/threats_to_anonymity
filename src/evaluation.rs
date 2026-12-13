use crate::correlation::{cross_correlation, dtw_similarity, pearson_correlation};
use crate::traffic::{calculate_ipats, generate_flow, simulate_network};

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

const METHODS: [&str; 3] = ["Pearson", "Cross-Correlation", "DTW"];

// Stores the scores obtained for a client-exit pair.
struct PairScore {
    client: usize,
    exit: usize,
    scores: [f64; 3],
}

impl PairScore {
    fn is_matching(&self) -> bool {
        self.client == self.exit
    }
}

// Compares every client against every exit.
fn evaluate_pairs(
    clients: &[Vec<u64>],
    exits: &[Vec<u64>],
) -> Result<Vec<PairScore>, &'static str> {
    (0..clients.len())
        .flat_map(|i| (0..exits.len()).map(move |j| (i, j)))
        .map(|(i, j)| {
            let pearson = pearson_correlation(&clients[i], &exits[j])?;

            let (_, cross) = cross_correlation(&clients[i], &exits[j], MAX_LAG, MIN_OVERLAP)?;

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
fn top1_accuracy(pairs: &[PairScore], method: usize) -> f64 {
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

// Evaluates a dataset and exports individual correlation scores.
fn report_dataset(
    name: &str,
    path: &str,
    clients: &[Vec<u64>],
    exits: &[Vec<u64>],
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

        let thresholds = match index {
            2 => [0.80, 0.85, 0.90, 0.95, 0.98],
            _ => [0.10, 0.30, 0.50, 0.70, 0.90],
        };

        thresholds.iter().for_each(|&threshold| {
            let (tpr, fpr) = classification_rates(&pairs, index, threshold);

            println!(
                "Threshold: {:.2} | TPR: {:.2}% | FPR: {:.2}%",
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
    )?;

    report_dataset(
        "Locally Misaligned Flows",
        "results/misaligned_scores.csv",
        &clients,
        &misaligned_exits,
    )?;

    Ok(())
}
