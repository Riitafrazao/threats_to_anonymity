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
}
