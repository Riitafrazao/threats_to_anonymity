use rand::{Rng, SeedableRng, rngs::StdRng};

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

#[cfg(test)]
mod tests {
    use super::*;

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
}
