use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allowed { remaining: u32 },
    Limited { retry_after: Duration },
}

pub trait RateLimiter: Send + Sync {
    fn check(&self, key: &str, now: Instant) -> Decision;
}

struct Window {
    started: Instant,
    count: u32,
}

pub struct FixedWindow {
    limit: u32,
    window: Duration,
    windows: Mutex<HashMap<String, Window>>,
}

impl FixedWindow {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            windows: Mutex::new(HashMap::new()),
        }
    }
}

impl RateLimiter for FixedWindow {
    fn check(&self, key: &str, now: Instant) -> Decision {
        let mut windows = self.windows.lock().unwrap();

        let entry = windows.entry(key.to_owned()).or_insert(Window {
            started: now,
            count: 0,
        });

        if now.saturating_duration_since(entry.started) >= self.window {
            *entry = Window {
                started: now,
                count: 0,
            };
        }

        if entry.count < self.limit {
            entry.count += 1;
            Decision::Allowed {
                remaining: self.limit - entry.count,
            }
        } else {
            let elapsed = now.saturating_duration_since(entry.started);
            Decision::Limited {
                retry_after: self.window - elapsed,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WINDOW: Duration = Duration::from_secs(10);

    #[test]
    fn counts_down_then_limits() {
        let limiter = FixedWindow::new(2, WINDOW);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 1 });
        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });
        assert_eq!(
            limiter.check("a", t0 + Duration::from_secs(4)),
            Decision::Limited {
                retry_after: Duration::from_secs(6)
            }
        );
    }

    #[test]
    fn resets_exactly_when_the_window_ends() {
        let limiter = FixedWindow::new(1, WINDOW);
        let t0 = Instant::now();

        limiter.check("a", t0);
        assert_eq!(
            limiter.check("a", t0 + WINDOW - Duration::from_millis(1)),
            Decision::Limited {
                retry_after: Duration::from_millis(1)
            }
        );
        assert_eq!(
            limiter.check("a", t0 + WINDOW),
            Decision::Allowed { remaining: 0 }
        );
    }

    #[test]
    fn keys_are_independent() {
        let limiter = FixedWindow::new(1, WINDOW);
        let t0 = Instant::now();

        limiter.check("a", t0);
        assert_eq!(limiter.check("b", t0), Decision::Allowed { remaining: 0 });
    }

    #[test]
    fn fixed_window_limitation_lets_119_requests_in_two_second_window() {
        let limiter = FixedWindow::new(60, Duration::from_secs(60));
        let t0 = Instant::now();

        let before_reset = t0 + Duration::from_secs(59);
        let at_reset = t0 + Duration::from_secs(60);

        let mut burst = vec![before_reset; 59];
        burst.extend(vec![at_reset; 60]);

        assert_eq!(burst.len(), 119);
        assert!(burst[118].duration_since(burst[0]) <= Duration::from_secs(2));

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 59 });
        for (i, now) in burst.into_iter().enumerate() {
            let decision = limiter.check("a", now);
            assert!(
                matches!(decision, Decision::Allowed { .. }),
                "burst request {} was not allowed: {decision:?}",
                i + 1
            );
        }
    }
}
