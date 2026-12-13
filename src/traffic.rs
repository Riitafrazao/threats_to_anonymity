use rand::{Rng, SeedableRng, rngs::StdRng};
// arrival times in microseconds
// extrair os padrões temporais de uma comunicação através dos intervalos entre pacotes (IPATs)
pub fn calculate_ipats(timestamps: &[u64]) -> Result<Vec<u64>, &'static str> {
    timestamps
        .windows(2)
        .map(|pair| {
            pair[1]
                .checked_sub(pair[0])
                .ok_or("Timestamps must be ordered")
        })
        .collect()
}

// simular uma sequência de chegadas de pacotes, com intervalos aleatórios entre eles.
pub fn generate_flow(packet_count: usize, seed: u64) -> Vec<u64> {
    let mut rng = StdRng::seed_from_u64(seed);

    (0..packet_count)
        .scan(0u64, |timestamp, index| {
            if index != 0 {
                *timestamp += rng.random_range(10_000..=100_000);
            }

            Some(*timestamp)
        })
        .collect()
}

/// Simulates network latency and random delay variations
/// while preserving packet order.
pub fn simulate_network(
    timestamps: &[u64],
    latency: u64,
    max_jitter: u64,
    seed: u64,
) -> Result<Vec<u64>, &'static str> {
    let mut rng = StdRng::seed_from_u64(seed);

    let observed: Vec<u64> = timestamps
        .iter()
        .map(|&timestamp| {
            let jitter = rng.random_range(0..=max_jitter);

            timestamp
                .checked_add(latency)
                .and_then(|t| t.checked_add(jitter))
                .ok_or("Timestamp overflow")
        })
        .collect::<Result<Vec<_>, _>>()?;

    if timestamps.windows(2).any(|p| p[0] > p[1]) || observed.windows(2).any(|p| p[0] > p[1]) {
        return Err("Timestamps must be ordered");
    }

    Ok(observed)
}

//testes
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calculates_correct_ipats() {
        let timestamps = [0, 20_000, 70_000, 100_000];

        let ipats = calculate_ipats(&timestamps).unwrap();

        assert_eq!(ipats, vec![20_000, 50_000, 30_000]);
    }

    #[test]
    fn handles_empty_traffic() {
        assert_eq!(calculate_ipats(&[]), Ok(vec![]));
    }

    #[test]
    fn handles_single_packet() {
        assert_eq!(calculate_ipats(&[100]), Ok(vec![]));
    }

    #[test]
    fn rejects_unordered_timestamps() {
        assert!(calculate_ipats(&[100, 50]).is_err());
    }

    #[test]
    fn handles_simultaneous_packets() {
        assert_eq!(calculate_ipats(&[100, 100]), Ok(vec![0]));
    }
    #[test]
    fn test_generate_flow() {
        let timestamps = generate_flow(100, 42);

        assert_eq!(timestamps.len(), 100);
        assert_eq!(timestamps[0], 0);

        let ipats = calculate_ipats(&timestamps).unwrap();

        assert!(ipats.iter().all(|ipat| (10_000..=100_000).contains(ipat)));
    }

    #[test]
    fn test_reproducibility() {
        assert_eq!(generate_flow(100, 42), generate_flow(100, 42));
    }

    #[test]
    fn test_empty_flow() {
        assert!(generate_flow(0, 42).is_empty());
    }

    #[test]
    fn test_network_without_jitter() {
        let timestamps = [0, 20_000, 70_000];

        assert_eq!(
            simulate_network(&timestamps, 40_000, 0, 42),
            Ok(vec![40_000, 60_000, 110_000])
        );
    }

    #[test]
    fn test_network_with_jitter() {
        let timestamps = generate_flow(100, 42);

        let observed = simulate_network(&timestamps, 40_000, 2_000, 43).unwrap();

        assert_eq!(timestamps.len(), observed.len());

        assert!(
            timestamps
                .iter()
                .zip(observed.iter())
                .all(|(&original, &delayed)| { (40_000..=42_000).contains(&(delayed - original)) })
        );
    }

    #[test]
    fn test_network_reproducibility() {
        let timestamps = generate_flow(100, 42);

        assert_eq!(
            simulate_network(&timestamps, 40_000, 2_000, 43),
            simulate_network(&timestamps, 40_000, 2_000, 43)
        );
    }

    #[test]
    fn test_network_overflow() {
        assert!(simulate_network(&[u64::MAX], 1, 0, 42).is_err());
    }
}
