mod correlation;
mod evaluation;
mod pcap;
mod traffic;

fn main() {
    match evaluation::evaluate_pearson() {
        Ok(()) => println!("\nExperiment completed successfully."),
        Err(error) => eprintln!("Experiment failed: {}", error),
    }
}
