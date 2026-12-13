mod correlation;
mod traffic;

use traffic::calculate_ipats;

fn main() {
    let timestamps = [0, 20_000, 70_000, 100_000];

    println!("Timestamps (us): {:?}", timestamps);

    match calculate_ipats(&timestamps) {
        Ok(ipats) => println!("IPATs (us): {:?}", ipats),
        Err(error) => eprintln!("Error: {}", error),
    }
}
