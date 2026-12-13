use crate::correlation::pearson_correlation;
use crate::traffic::{calculate_ipats, generate_flow, simulate_network};

const PACKET_COUNT: usize = 1_000;
const LATENCY: u64 = 40_000;
const MAX_JITTER: u64 = 2_000;

/// Evaluates Pearson correlation using synthetic traffic.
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
