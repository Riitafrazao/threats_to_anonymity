use crate::heartbeat::HeartbeatStatus;

// Represents the defensive decision of the mix.
#[derive(Debug, PartialEq, Eq)]
pub enum ReleaseDecision {
    Wait,
    Release,
    HoldAndAlert,
}

// Determines whether a simulated batch can be released.
pub fn release_decision(status: &HeartbeatStatus) -> ReleaseDecision {
    match status {
        HeartbeatStatus::Pending => ReleaseDecision::Wait,

        HeartbeatStatus::Received { .. } => ReleaseDecision::Release,

        HeartbeatStatus::TimedOut { .. } => ReleaseDecision::HoldAndAlert,
    }
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;
    use crate::heartbeat::check_heartbeat;

    #[test]
    fn test_pending_decision() {
        assert_eq!(
            release_decision(&HeartbeatStatus::Pending),
            ReleaseDecision::Wait
        );
    }

    #[test]
    fn test_received_decision() {
        assert_eq!(
            release_decision(&HeartbeatStatus::Received { round_trip_ms: 40 }),
            ReleaseDecision::Release
        );
    }

    #[test]
    fn test_timeout_decision() {
        assert_eq!(
            release_decision(&HeartbeatStatus::TimedOut { elapsed_ms: 100 }),
            ReleaseDecision::HoldAndAlert
        );
    }

    #[test]
    fn test_defensive_evaluation() {
        let timeout = 100;

        // Benign observations with different network delays.
        let normal = [
            (Some(40), 100),
            (Some(70), 100),
            (Some(100), 100),
            (Some(120), 120),
        ];

        // Synthetic communication interruptions.
        let interrupted = [(None, 100), (None, 120)];

        let count_alarms = |observations: &[(Option<u64>, u64)]| {
            observations
                .iter()
                .filter(|&&(received, current)| {
                    let status = check_heartbeat(0, received, current, timeout).unwrap();

                    release_decision(&status) == ReleaseDecision::HoldAndAlert
                })
                .count()
        };

        let false_alarms = count_alarms(&normal);
        let detected = count_alarms(&interrupted);

        let false_alarm_rate = 100.0 * false_alarms as f64 / normal.len() as f64;

        let detection_rate = 100.0 * detected as f64 / interrupted.len() as f64;

        println!("\nDefensive Evaluation");
        println!("Timeout: {} ms", timeout);
        println!("Normal observations: {}", normal.len());
        println!("Interrupted observations: {}", interrupted.len());
        println!("False alarms: {}", false_alarms);
        println!("Detected interruptions: {}", detected);
        println!("False alarm rate: {:.2}%", false_alarm_rate);
        println!("Detection rate: {:.2}%", detection_rate);

        assert_eq!(false_alarms, 1);
        assert_eq!(detected, 2);
    }
}
