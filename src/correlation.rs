// Computes the arithmetic mean of a sequence.
fn mean(values: &[u64]) -> f64 {
    values.iter().map(|&x| x as f64).sum::<f64>() / values.len() as f64
}

// Measures the linear correlation between two IPAT sequences.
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

// Computes Pearson correlation at a specific lag.
pub fn correlation_at_lag(
    x: &[u64],
    y: &[u64],
    lag: i32,
    min_overlap: usize,
) -> Result<f64, &'static str> {
    let (start_x, start_y) = match lag {
        l if l < 0 => (l.unsigned_abs() as usize, 0),
        l => (0, l as usize),
    };

    let overlap = x
        .len()
        .saturating_sub(start_x)
        .min(y.len().saturating_sub(start_y));

    if overlap < min_overlap.max(2) {
        return Err("Insufficient overlapping IPATs");
    }

    pearson_correlation(
        &x[start_x..start_x + overlap],
        &y[start_y..start_y + overlap],
    )
}

// Finds the highest Pearson correlation across multiple lags.
pub fn cross_correlation(
    x: &[u64],
    y: &[u64],
    max_lag: i32,
    min_overlap: usize,
) -> Result<(i32, f64), &'static str> {
    if max_lag < 0 {
        return Err("Maximum lag must be non-negative");
    }

    (-max_lag..=max_lag)
        .filter_map(|lag| {
            correlation_at_lag(x, y, lag, min_overlap)
                .ok()
                .map(|score| (lag, score))
        })
        .max_by(|a, b| {
            a.1.total_cmp(&b.1)
                .then_with(|| b.0.unsigned_abs().cmp(&a.0.unsigned_abs()))
        })
        .ok_or("No valid correlation found")
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    const EPSILON: f64 = 1e-10;

    // Pearson correlation tests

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

    // Cross-correlation tests

    #[test]
    fn test_cross_correlation_zero_lag() {
        let x = [20, 50, 30, 80, 40];

        let (lag, score) = cross_correlation(&x, &x, 2, 4).unwrap();

        assert_eq!(lag, 0);
        assert!((score - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_cross_correlation_positive_lag() {
        let x = [20, 50, 30, 80, 40];
        let y = [90, 20, 50, 30, 80];

        let (lag, score) = cross_correlation(&x, &y, 2, 4).unwrap();

        assert_eq!(lag, 1);
        assert!((score - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_cross_correlation_negative_lag() {
        let x = [90, 20, 50, 30, 80];
        let y = [20, 50, 30, 80, 40];

        let (lag, score) = cross_correlation(&x, &y, 2, 4).unwrap();

        assert_eq!(lag, -1);
        assert!((score - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_cross_correlation_different_lengths() {
        let x = [20, 50, 30, 80, 40];
        let y = [20, 50, 30, 80];

        let (lag, score) = cross_correlation(&x, &y, 1, 4).unwrap();

        assert_eq!(lag, 0);
        assert!((score - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_cross_correlation_insufficient_overlap() {
        assert!(cross_correlation(&[1, 2], &[1, 2], 2, 3).is_err());
    }

    #[test]
    fn test_cross_correlation_invalid_lag() {
        assert!(cross_correlation(&[1, 2], &[1, 2], -1, 2).is_err());
    }
}
