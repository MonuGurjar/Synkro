use rand::Rng;
use std::time::Duration;

/// Bounded exponential backoff with jitter for peer reconnection (NET-004).
#[derive(Debug, Clone)]
pub struct BackoffPolicy {
    pub initial_delay: Duration,
    pub max_delay: Duration,
    pub multiplier: f64,
    pub jitter_ratio: f64,
}

impl Default for BackoffPolicy {
    fn default() -> Self {
        Self {
            initial_delay: Duration::from_millis(250),
            max_delay: Duration::from_secs(30),
            multiplier: 2.0,
            jitter_ratio: 0.2,
        }
    }
}

impl BackoffPolicy {
    /// Computes the next backoff delay for `attempt` (0-indexed), bounded by `max_delay` with jitter.
    pub fn next_delay(&self, attempt: u32) -> Duration {
        let exp = self.multiplier.powi(attempt.min(30) as i32);
        let base_ms = (self.initial_delay.as_millis() as f64) * exp;
        let capped_ms = base_ms.min(self.max_delay.as_millis() as f64);

        let jitter_span = capped_ms * self.jitter_ratio.clamp(0.0, 0.5);
        let offset = if jitter_span > 0.0 {
            rand::thread_rng().gen_range(-jitter_span..=jitter_span)
        } else {
            0.0
        };
        let final_ms = (capped_ms + offset).clamp(1.0, self.max_delay.as_millis() as f64);
        Duration::from_millis(final_ms.round() as u64)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backoff_is_bounded() {
        let policy = BackoffPolicy {
            initial_delay: Duration::from_millis(100),
            max_delay: Duration::from_secs(5),
            multiplier: 2.0,
            jitter_ratio: 0.2,
        };
        for attempt in 0..20 {
            let d = policy.next_delay(attempt);
            assert!(d <= Duration::from_secs(5));
            assert!(d >= Duration::from_millis(1));
        }
    }
}
