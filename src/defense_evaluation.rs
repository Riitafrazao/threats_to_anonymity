use crate::defense::{ReleaseDecision, release_decision};
use crate::heartbeat::check_heartbeat;
use crate::mix::ThresholdMix;

// Evaluates the message overhead of the dummy generation model.
fn evaluate_dummy_overhead() {
    println!("\nDummy Messages Evaluation");

    [0, 1, 2, 3, 5].iter().for_each(|&count| {
        let mut mix = ThresholdMix::new(5, count).unwrap();

        let batch = (0..5).find_map(|_| mix.receive()).unwrap();

        println!(
            "Dummies: {} | Batch size: {} | Overhead: {:.2}%",
            count,
            batch.total_messages(),
            batch.overhead_percent()
        );
    });
}

// Evaluates false alarms using synthetic benign delays.
fn evaluate_heartbeat_timeouts() {
    let delays = [20, 40, 60, 80, 100, 120, 150, 200];

    println!("\nHeartbeat Evaluation ");

    [50, 100, 150, 200].iter().for_each(|&timeout| {
        let false_alarms = delays
            .iter()
            .filter(|&&delay| {
                let status = check_heartbeat(0, Some(delay), delay.max(timeout), timeout).unwrap();

                release_decision(&status) == ReleaseDecision::HoldAndAlert
            })
            .count();

        let false_alarm_rate = 100.0 * false_alarms as f64 / delays.len() as f64;

        println!(
            "Timeout: {} ms | False alarms: {} | Rate: {:.2}%",
            timeout, false_alarms, false_alarm_rate
        );
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_defense_evaluation() {
        evaluate_dummy_overhead();
        evaluate_heartbeat_timeouts();
    }
}

#[test]
fn test_latency_and_detection_time() {
    let delays = [20u64, 40, 60, 80, 100, 120, 150, 200];

    let batch_ready_at = 60;
    let polling_interval = 30;

    let configurations = [
        (50u64, 0.0, 60),
        (100, 12.0, 120),
        (150, 30.0, 150),
        (200, 43.75, 210),
    ];

    println!("\nLatency and Detection Time Evaluation");

    configurations
        .iter()
        .for_each(|&(timeout, expected_latency, expected_detection)| {
            // Measures additional waiting time for accepted heartbeats.
            let waiting_times: Vec<u64> = delays
                .iter()
                .filter(|&&delay| delay <= timeout)
                .map(|&delay| delay.saturating_sub(batch_ready_at))
                .collect();

            let mean_latency =
                waiting_times.iter().sum::<u64>() as f64 / waiting_times.len() as f64;

            let held = delays.len() - waiting_times.len();

            // Observes a simulated missing heartbeat at polling intervals.
            let detection_time = (0..=300u64)
                .step_by(polling_interval)
                .find(|&current| {
                    let status = check_heartbeat(0, None, current, timeout).unwrap();

                    release_decision(&status) == ReleaseDecision::HoldAndAlert
                })
                .unwrap();

            println!(
                "Timeout: {} ms | Mean added latency: {:.2} ms \
                 | Held batches: {} | Detection time: {} ms",
                timeout, mean_latency, held, detection_time
            );

            assert_eq!(mean_latency, expected_latency);
            assert_eq!(detection_time, expected_detection);
        });
}
