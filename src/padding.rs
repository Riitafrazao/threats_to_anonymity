use rand::{Rng, SeedableRng, rngs::StdRng};

// ============================================================
// Random Padding
// ============================================================

/// Inserts randomly timed dummy packets into a traffic flow.
pub fn random_padding(
    timestamps: &[u64],
    dummy_count: usize,
    seed: u64,
) -> Result<Vec<u64>, &'static str> {
    if timestamps.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err("Timestamps must be ordered");
    }

    if dummy_count == 0 {
        return Ok(timestamps.to_vec());
    }

    let (start, end) = match (timestamps.first(), timestamps.last()) {
        (Some(&start), Some(&end)) => (start, end),
        _ => return Err("Cannot pad an empty flow"),
    };

    let mut rng = StdRng::seed_from_u64(seed);

    let dummy_packets = (0..dummy_count).map(|_| rng.random_range(start..=end));

    let mut padded: Vec<u64> = timestamps.iter().copied().chain(dummy_packets).collect();

    padded.sort_unstable();

    Ok(padded)
}

// ============================================================
// Constant-Rate Padding
// ============================================================

/// Schedules the transmission of each original packet.
fn constant_rate_schedule(timestamps: &[u64], interval: u64) -> Result<Vec<u64>, &'static str> {
    if interval == 0 {
        return Err("Interval must be positive");
    }

    if timestamps.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err("Timestamps must be ordered");
    }

    let start = match timestamps.first() {
        Some(&timestamp) => timestamp,
        None => return Ok(vec![]),
    };

    timestamps
        .iter()
        .skip(1)
        .try_fold(vec![start], |mut scheduled, &timestamp| {
            let earliest = (timestamp - start)
                .div_ceil(interval)
                .checked_mul(interval)
                .and_then(|offset| start.checked_add(offset))
                .ok_or("Timestamp overflow")?;

            let next = scheduled
                .last()
                .unwrap()
                .checked_add(interval)
                .ok_or("Timestamp overflow")?
                .max(earliest);

            scheduled.push(next);

            Ok(scheduled)
        })
}

/// Generates all real and dummy transmission slots.
pub fn constant_rate_padding(timestamps: &[u64], interval: u64) -> Result<Vec<u64>, &'static str> {
    let scheduled = constant_rate_schedule(timestamps, interval)?;

    match (scheduled.first(), scheduled.last()) {
        (Some(&start), Some(&end)) => {
            let last_slot = (end - start) / interval;

            Ok((0..=last_slot)
                .map(|slot| start + slot * interval)
                .collect())
        }

        _ => Ok(vec![]),
    }
}

/// Calculates the additional delay of each original packet.
pub fn constant_rate_delays(timestamps: &[u64], interval: u64) -> Result<Vec<u64>, &'static str> {
    let scheduled = constant_rate_schedule(timestamps, interval)?;

    Ok(scheduled
        .iter()
        .zip(timestamps)
        .map(|(&scheduled, &original)| scheduled - original)
        .collect())
}

// ============================================================
// Adaptive Padding
// ============================================================

/// Fills idle traffic gaps with randomly timed dummy packets.
pub fn adaptive_padding(
    timestamps: &[u64],
    min_timeout: u64,
    max_timeout: u64,
    seed: u64,
) -> Result<Vec<u64>, &'static str> {
    if min_timeout == 0 || min_timeout > max_timeout {
        return Err("Invalid timeout range");
    }

    if timestamps.windows(2).any(|pair| pair[0] > pair[1]) {
        return Err("Timestamps must be ordered");
    }

    let mut rng = StdRng::seed_from_u64(seed);

    let padded = timestamps
        .windows(2)
        .flat_map(|pair| {
            let start = pair[0];
            let end = pair[1];

            let mut current = start;

            let dummies = std::iter::from_fn(|| {
                let timeout = rng.random_range(min_timeout..=max_timeout);

                if timeout >= end - current {
                    return None;
                }

                current += timeout;

                Some(current)
            });

            std::iter::once(start).chain(dummies).collect::<Vec<u64>>()
        })
        .chain(timestamps.last().copied())
        .collect();

    Ok(padded)
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    // --------------------------------------------------------
    // Random Padding Tests
    // --------------------------------------------------------

    #[test]
    fn test_random_padding_count() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let padded = random_padding(&timestamps, 10, 42).unwrap();

        assert_eq!(padded.len(), 14);
    }

    #[test]
    fn test_random_padding_order_and_preservation() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let padded = random_padding(&timestamps, 100, 42).unwrap();

        assert!(padded.windows(2).all(|p| p[0] <= p[1]));

        assert!(
            timestamps
                .iter()
                .all(|timestamp| padded.contains(timestamp))
        );

        assert_eq!(padded.first(), timestamps.first());
        assert_eq!(padded.last(), timestamps.last());
    }

    #[test]
    fn test_random_padding_reproducibility() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        assert_eq!(
            random_padding(&timestamps, 100, 42),
            random_padding(&timestamps, 100, 42)
        );
    }

    #[test]
    fn test_zero_padding() {
        let timestamps = [0, 20_000, 70_000];

        assert_eq!(random_padding(&timestamps, 0, 42), Ok(timestamps.to_vec()));
    }

    #[test]
    fn test_invalid_padding_input() {
        assert!(random_padding(&[], 10, 42).is_err());

        assert!(random_padding(&[100, 50], 10, 42).is_err());

        assert_eq!(random_padding(&[], 0, 42), Ok(vec![]));
    }

    // --------------------------------------------------------
    // Constant-Rate Padding Tests
    // --------------------------------------------------------

    #[test]
    fn test_constant_rate_padding() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        assert_eq!(
            constant_rate_padding(&timestamps, 30_000),
            Ok(vec![0, 30_000, 60_000, 90_000, 120_000])
        );
    }

    #[test]
    fn test_constant_rate_intervals() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let padded = constant_rate_padding(&timestamps, 10_000).unwrap();

        assert!(padded.windows(2).all(|pair| pair[1] - pair[0] == 10_000));
    }

    #[test]
    fn test_constant_rate_packet_queue() {
        let timestamps = [0, 0, 5_000];

        assert_eq!(
            constant_rate_padding(&timestamps, 10_000),
            Ok(vec![0, 10_000, 20_000])
        );
    }

    #[test]
    fn test_constant_rate_empty_flow() {
        assert_eq!(constant_rate_padding(&[], 10_000), Ok(vec![]));
    }

    #[test]
    fn test_constant_rate_invalid_input() {
        assert!(constant_rate_padding(&[0, 100], 0).is_err());

        assert!(constant_rate_padding(&[100, 50], 10).is_err());
    }

    #[test]
    fn test_constant_rate_overflow() {
        assert!(constant_rate_padding(&[u64::MAX - 5, u64::MAX], 10).is_err());
    }

    // --------------------------------------------------------
    // Constant-Rate Latency Tests
    // --------------------------------------------------------

    #[test]
    fn test_constant_rate_delays() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        assert_eq!(
            constant_rate_delays(&timestamps, 30_000),
            Ok(vec![0, 10_000, 20_000, 20_000])
        );
    }

    #[test]
    fn test_constant_rate_queue_delays() {
        let timestamps = [0, 0, 5_000];

        assert_eq!(
            constant_rate_delays(&timestamps, 10_000),
            Ok(vec![0, 10_000, 15_000])
        );
    }

    #[test]
    fn test_constant_rate_empty_delays() {
        assert_eq!(constant_rate_delays(&[], 10_000), Ok(vec![]));
    }

    #[test]
    fn test_constant_rate_invalid_delays() {
        assert!(constant_rate_delays(&[0, 100], 0).is_err());

        assert!(constant_rate_delays(&[100, 50], 10).is_err());

        assert!(constant_rate_delays(&[u64::MAX - 5, u64::MAX], 10).is_err());
    }

    // --------------------------------------------------------
    // Adaptive Padding Tests
    // --------------------------------------------------------

    #[test]
    fn test_adaptive_padding_long_gap() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        assert_eq!(
            adaptive_padding(&timestamps, 30_000, 30_000, 42),
            Ok(vec![0, 20_000, 50_000, 70_000, 100_000])
        );
    }

    #[test]
    fn test_adaptive_padding_short_gaps() {
        let timestamps = [0, 10_000, 20_000];

        assert_eq!(
            adaptive_padding(&timestamps, 30_000, 50_000, 42),
            Ok(timestamps.to_vec())
        );
    }

    #[test]
    fn test_adaptive_padding_preservation() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let padded = adaptive_padding(&timestamps, 5_000, 15_000, 42).unwrap();

        assert!(padded.windows(2).all(|p| p[0] <= p[1]));

        assert!(
            timestamps
                .iter()
                .all(|timestamp| padded.contains(timestamp))
        );

        assert_eq!(padded.first(), timestamps.first());
        assert_eq!(padded.last(), timestamps.last());
    }

    #[test]
    fn test_adaptive_padding_reproducibility() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        assert_eq!(
            adaptive_padding(&timestamps, 5_000, 15_000, 42),
            adaptive_padding(&timestamps, 5_000, 15_000, 42)
        );
    }

    #[test]
    fn test_adaptive_padding_empty_flow() {
        assert_eq!(adaptive_padding(&[], 10_000, 20_000, 42), Ok(vec![]));
    }

    #[test]
    fn test_adaptive_padding_invalid_input() {
        assert!(adaptive_padding(&[0, 100], 0, 10, 42).is_err());

        assert!(adaptive_padding(&[0, 100], 20, 10, 42).is_err());

        assert!(adaptive_padding(&[100, 50], 10, 20, 42).is_err());
    }
}
