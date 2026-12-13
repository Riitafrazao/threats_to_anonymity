mod correlation;
mod evaluation;
mod pcap;
mod traffic;

fn main() {
    match evaluation::evaluate_pearson().and_then(|_| evaluation::evaluate_cross_correlation()) {
        Ok(()) => println!("\nExperiments completed successfully."),
        Err(error) => eprintln!("Experiment failed: {}", error),
    }
}
