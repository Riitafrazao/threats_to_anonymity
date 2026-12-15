mod correlation;
mod dataset;
#[cfg(test)]
mod defense;
#[cfg(test)]
mod defense_evaluation;
mod evaluation;
#[cfg(test)]
mod heartbeat;
#[cfg(test)]
mod mix;
mod padding;
mod padding_evaluation;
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

    padding_evaluation::evaluate_padding()?;

    println!("\nExperiments completed successfully.");

    Ok(())
}
