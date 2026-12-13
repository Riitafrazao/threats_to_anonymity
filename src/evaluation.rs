use crate::correlation::{cross_correlation, pearson_correlation};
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
