mod capture_padding;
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

// `cargo run --release` runs every experiment; `cargo run --release -- capture-padding`
// runs only the padding of the captured PCAPs (Part 2), which is the slowest part.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    if std::env::args().nth(1).as_deref() == Some("capture-padding") {
        return capture_padding::evaluate_capture_padding();
    }

    evaluation::evaluate_pearson()?;
    evaluation::evaluate_cross_correlation()?;
    evaluation::evaluate_correlation_methods()?;
    evaluation::evaluate_multiple_flows()?;

    for capture in [
        &evaluation::DOCKER,
        &evaluation::SHADOW,
        &evaluation::SHADOW_MARKOV,
        &evaluation::TORNET,
        &evaluation::TORNET_MARKOV,
    ] {
        evaluation::evaluate_captured_sessions(capture)?;
        evaluation::evaluate_captured_flows(capture)?;
    }

    evaluation::evaluate_seed_variability(
        "Shadow",
        evaluation::SHADOW.dir,
        "data/pcaps/shadow-seeds/pauses",
    )?;
    evaluation::evaluate_seed_variability(
        "Shadow Markov",
        evaluation::SHADOW_MARKOV.dir,
        "data/pcaps/shadow-seeds/markov",
    )?;

    padding_evaluation::evaluate_padding()?;
    capture_padding::evaluate_capture_padding()?;

    println!("\nExperiments completed successfully.");

    Ok(())
}
