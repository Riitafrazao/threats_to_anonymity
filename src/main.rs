mod correlation;
mod dataset;
mod evaluation;
mod padding;
mod pcap;
mod traffic;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    evaluation::evaluate_pearson()?;
    evaluation::evaluate_cross_correlation()?;
    evaluation::evaluate_correlation_methods()?;
    evaluation::evaluate_multiple_flows()?;

    for capture in [
        &evaluation::DOCKER,
        &evaluation::SHADOW,
        &evaluation::TORNET,
    ] {
        evaluation::evaluate_captured_sessions(capture)?;
        evaluation::evaluate_captured_flows(capture)?;
    }

    println!("\nExperiments completed successfully.");

    Ok(())
}
