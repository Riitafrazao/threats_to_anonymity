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

// Computes the relative difference between two IPATs.
fn relative_distance(x: u64, y: u64) -> f64 {
    x.abs_diff(y) as f64 / x.max(y).max(1) as f64
}

// Measures similarity using flexible temporal alignment.
pub fn dtw_similarity(x: &[u64], y: &[u64]) -> Result<f64, &'static str> {
    if x.is_empty() || y.is_empty() {
        return Err("Sequences must not be empty");
    }

    let initial: Vec<f64> = std::iter::once(0.0)
        .chain(std::iter::repeat_n(f64::INFINITY, y.len()))
        .collect();

    let last_row = x.iter().fold(initial, |previous, &xi| {
        std::iter::once(f64::INFINITY)
            .chain(y.iter().enumerate().scan(f64::INFINITY, |left, (j, &yj)| {
                let cost = relative_distance(xi, yj);

                let best = previous[j].min(previous[j + 1]).min(*left);

                let current = cost + best;

                *left = current;

                Some(current)
            }))
            .collect::<Vec<f64>>()
    });

    let distance = last_row[y.len()];
    let normalized = distance / x.len().max(y.len()) as f64;

    Ok(1.0 / (1.0 + normalized))
}

//testes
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

    // Dynamic Time Warping tests

    #[test]
    fn test_dtw_identical_sequences() {
        let x = [20, 50, 30, 80, 40];

        let score = dtw_similarity(&x, &x).unwrap();

        assert!((score - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_dtw_different_lengths() {
        let x = [20, 50, 30, 80, 40];
        let y = [20, 50, 50, 30, 80, 40];

        let score = dtw_similarity(&x, &y).unwrap();

        assert!((score - 1.0).abs() < EPSILON);
    }

    #[test]
    fn test_dtw_different_sequences() {
        let x = [10, 20, 30];
        let y = [80, 90, 100];

        let score = dtw_similarity(&x, &y).unwrap();

        assert!((0.0..1.0).contains(&score));
    }

    #[test]
    fn test_dtw_empty_sequence() {
        assert!(dtw_similarity(&[], &[1, 2]).is_err());
        assert!(dtw_similarity(&[], &[]).is_err());
    }

    #[test]
    fn test_dtw_symmetry() {
        let x = [20, 50, 30];
        let y = [20, 50, 50, 30];

        let xy = dtw_similarity(&x, &y).unwrap();
        let yx = dtw_similarity(&y, &x).unwrap();

        assert!((xy - yx).abs() < EPSILON);
    }

    #[test]
    fn test_dtw_zero_values() {
        let score = dtw_similarity(&[0, 0], &[0, 0]).unwrap();

        assert!((score - 1.0).abs() < EPSILON);
    }
}

//guardar este link para report:
// Herrmann, M., Tan, C. W., & Webb, G. I. (2023). Parameterizing the cost function of dynamic time warping with application to time series classification. Data Mining and Knowledge Discovery, 37, 2024–2045.
//Scientific paper — DOI: 10.1007/s10618-023-00926-8
