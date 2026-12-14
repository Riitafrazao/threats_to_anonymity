mod correlation;
mod dataset;
mod evaluation;
mod padding;
mod padding_evaluation;
mod pcap;
mod traffic;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    evaluation::evaluate_pearson()?;
    evaluation::evaluate_cross_correlation()?;
    evaluation::evaluate_correlation_methods()?;
    evaluation::evaluate_multiple_flows()?;
    evaluation::evaluate_docker_sessions()?;
    evaluation::evaluate_docker_flows()?;

    padding_evaluation::evaluate_padding()?;

    println!("\nExperiments completed successfully.");

    Ok(())
}
