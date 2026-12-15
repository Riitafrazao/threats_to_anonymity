// Represents the composition of a simulated outgoing batch.
#[derive(Debug, PartialEq, Eq)]
pub struct Batch {
    pub original_count: usize,
    pub dummy_count: usize,
}

impl Batch {
    // Returns the total number of messages in the batch.
    pub fn total_messages(&self) -> usize {
        self.original_count + self.dummy_count
    }

    // Calculates the additional message overhead.
    pub fn overhead_percent(&self) -> f64 {
        100.0 * self.dummy_count as f64 / self.original_count as f64
    }
}

// Offline model of a threshold mix with dummy generation.
pub struct ThresholdMix {
    threshold: usize,
    dummy_count: usize,
    pending: usize,
}

impl ThresholdMix {
    // Creates a new mix with configurable dummy generation.
    pub fn new(threshold: usize, dummy_count: usize) -> Result<Self, &'static str> {
        if threshold == 0 {
            return Err("Threshold must be positive");
        }

        threshold
            .checked_add(dummy_count)
            .ok_or("Batch size overflow")?;

        Ok(Self {
            threshold,
            dummy_count,
            pending: 0,
        })
    }

    // Registers an incoming synthetic message.
    pub fn receive(&mut self) -> Option<Batch> {
        self.pending += 1;

        match self.pending == self.threshold {
            true => {
                let batch = Batch {
                    original_count: self.pending,
                    dummy_count: self.dummy_count,
                };

                self.pending = 0;

                Some(batch)
            }

            false => None,
        }
    }

    // Returns the number of pending messages.
    pub fn pending_count(&self) -> usize {
        self.pending
    }
}

// ============================================================
// Unit Tests
// ============================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_invalid_threshold() {
        assert!(ThresholdMix::new(0, 2).is_err());
    }

    #[test]
    fn test_batch_size_overflow() {
        assert!(ThresholdMix::new(usize::MAX, 1).is_err());
    }

    #[test]
    fn test_threshold_not_reached() {
        let mut mix = ThresholdMix::new(5, 2).unwrap();

        (0..4).for_each(|_| {
            assert!(mix.receive().is_none());
        });

        assert_eq!(mix.pending_count(), 4);
    }

    #[test]
    fn test_baseline_batch() {
        let mut mix = ThresholdMix::new(5, 0).unwrap();

        let batches: Vec<_> = (0..5).filter_map(|_| mix.receive()).collect();

        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].original_count, 5);
        assert_eq!(batches[0].dummy_count, 0);
        assert_eq!(batches[0].total_messages(), 5);
        assert_eq!(batches[0].overhead_percent(), 0.0);
    }

    #[test]
    fn test_dummy_generation() {
        let mut mix = ThresholdMix::new(5, 2).unwrap();

        let batches: Vec<_> = (0..5).filter_map(|_| mix.receive()).collect();

        assert_eq!(batches.len(), 1);
        assert_eq!(batches[0].original_count, 5);
        assert_eq!(batches[0].dummy_count, 2);
        assert_eq!(batches[0].total_messages(), 7);
        assert_eq!(batches[0].overhead_percent(), 40.0);
    }

    #[test]
    fn test_multiple_batches() {
        let mut mix = ThresholdMix::new(5, 2).unwrap();

        let batches: Vec<_> = (0..12).filter_map(|_| mix.receive()).collect();

        assert_eq!(batches.len(), 2);

        assert!(
            batches
                .iter()
                .all(|batch| { batch.original_count == 5 && batch.dummy_count == 2 })
        );

        assert_eq!(mix.pending_count(), 2);
    }
}
