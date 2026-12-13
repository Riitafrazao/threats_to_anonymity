fn mean(values: &[u64]) -> f64 {
    values.iter().map(|&x| x as f64).sum::<f64>() / values.len() as f64
}
/// Measures the linear correlation between two IPAT sequences.
pub fn pearson_correlation(x: &[u64], y: &[u64]) -> Result<f64, &'static str> {
    if x.len() != y.len() || x.len() < 2 {
        return Err("Invalid sequence lengths");
    }

    let mean_x = mean(x);
    let mean_y = mean(y);

    let (numerator, sum_x, sum_y) = x
        .iter()
        .zip(y.iter())
        .map(|(&xi, &yi)| (xi as f64 - mean_x, yi as f64 - mean_y))
        .fold((0.0, 0.0, 0.0), |(num, sx, sy), (dx, dy)| {
            (num + dx * dy, sx + dx.powi(2), sy + dy.powi(2))
        });

    let denominator = (sum_x * sum_y).sqrt();

    match denominator {
        0.0 => Err("Correlation is undefined for constant sequences"),
        _ => Ok((numerator / denominator).clamp(-1.0, 1.0)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f64 = 1e-10;

    #[test]
    fn test_positive_correlation() {
        let r = pearson_correlation(&[10, 20, 30], &[20, 40, 60]).unwrap();

        assert!((r - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_negative_correlation() {
        let r = pearson_correlation(&[10, 20, 30], &[30, 20, 10]).unwrap();

        assert!((r + 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_zero_correlation() {
        let r = pearson_correlation(&[1, 2, 3], &[2, 1, 2]).unwrap();

        assert!(r.abs() < EPSILON);
    }

    #[test]
    fn test_different_lengths() {
        assert!(pearson_correlation(&[1, 2], &[1, 2, 3]).is_err());
    }

    #[test]
    fn test_constant_sequence() {
        assert!(pearson_correlation(&[5, 5, 5], &[1, 2, 3]).is_err());
    }

    #[test]
    fn test_insufficient_data() {
        assert!(pearson_correlation(&[], &[]).is_err());
        assert!(pearson_correlation(&[1], &[2]).is_err());
    }
}
