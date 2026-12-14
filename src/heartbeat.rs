#[derive(Debug, PartialEq, Eq)]
pub enum HeartbeatStatus {
    Pending,
    Received { round_trip_ms: u64 },
    TimedOut { elapsed_ms: u64 },
}

// Evaluates a heartbeat using simulated timestamps.
pub fn check_heartbeat(
    sent_at: u64,
    received_at: Option<u64>,
    current_time: u64,
    timeout: u64,
) -> Result<HeartbeatStatus, &'static str> {
    if timeout == 0 {
        return Err("Timeout must be positive");
    }

    if current_time < sent_at {
        return Err("Invalid current time");
    }

    let deadline = sent_at.checked_add(timeout).ok_or("Deadline overflow")?;

    if let Some(received) = received_at {
        if received < sent_at || received > current_time {
            return Err("Invalid reception time");
        }

        if received <= deadline {
            return Ok(HeartbeatStatus::Received {
                round_trip_ms: received - sent_at,
            });
        }
    }

    match current_time >= deadline {
        true => Ok(HeartbeatStatus::TimedOut {
            elapsed_ms: current_time - sent_at,
        }),

        false => Ok(HeartbeatStatus::Pending),
    }
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_pending_heartbeat() {
        assert_eq!(
            check_heartbeat(0, None, 50, 100),
            Ok(HeartbeatStatus::Pending)
        );
    }

    #[test]
    fn test_received_heartbeat() {
        assert_eq!(
            check_heartbeat(0, Some(40), 50, 100),
            Ok(HeartbeatStatus::Received { round_trip_ms: 40 })
        );
    }

    #[test]
    fn test_heartbeat_at_deadline() {
        assert_eq!(
            check_heartbeat(0, Some(100), 100, 100),
            Ok(HeartbeatStatus::Received { round_trip_ms: 100 })
        );
    }

    #[test]
    fn test_missing_heartbeat() {
        assert_eq!(
            check_heartbeat(0, None, 120, 100),
            Ok(HeartbeatStatus::TimedOut { elapsed_ms: 120 })
        );
    }

    #[test]
    fn test_late_heartbeat() {
        assert_eq!(
            check_heartbeat(0, Some(110), 120, 100),
            Ok(HeartbeatStatus::TimedOut { elapsed_ms: 120 })
        );
    }

    #[test]
    fn test_invalid_timestamps() {
        assert!(check_heartbeat(100, None, 50, 100).is_err());

        assert!(check_heartbeat(100, Some(50), 150, 100).is_err());

        assert!(check_heartbeat(0, Some(200), 100, 100).is_err());
    }

    #[test]
    fn test_invalid_timeout() {
        assert!(check_heartbeat(0, None, 0, 0).is_err());

        assert!(check_heartbeat(u64::MAX, None, u64::MAX, 1).is_err());
    }
}
