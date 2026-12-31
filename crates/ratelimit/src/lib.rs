use std::{
    collections::{HashMap, VecDeque},
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    Allowed { remaining: u32 },
    Limited { retry_after: Duration },
}

const IDLE_TIMEOUT: Duration = Duration::from_secs(10 * 60);

pub trait RateLimiter: Send + Sync {
    fn check(&self, key: &str, now: Instant) -> Decision;
    fn clean(&self, now: Instant);
}

// Fixed window rate limiter

struct Window {
    started: Instant,
    count: u32,
    last_seen: Instant,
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
            last_seen: now,
        });

        if now.saturating_duration_since(entry.started) >= self.window {
            *entry = Window {
                started: now,
                count: 0,
                last_seen: now,
            };
        }

        if entry.count < self.limit {
            entry.count += 1;
            entry.last_seen = now;
            Decision::Allowed {
                remaining: self.limit - entry.count,
            }
        } else {
            let elapsed = now.saturating_duration_since(entry.started);
            entry.last_seen = now;
            Decision::Limited {
                retry_after: self.window - elapsed,
            }
        }
    }

    fn clean(&self, now: Instant) {
        let mut windows = self.windows.lock().unwrap();
        windows.retain(|_, window| {
            now.saturating_duration_since(window.last_seen) < IDLE_TIMEOUT
                || now.saturating_duration_since(window.started) < self.window
        });
    }
}

// Token bucket rate limiter

struct Bucket {
    tokens: f64,
    last_refill: Instant,
}

pub struct TokenBucket {
    capacity: u32,
    refill_rate: f64, // tokens per second
    buckets: Mutex<HashMap<String, Bucket>>,
}

impl TokenBucket {
    pub fn new(capacity: u32, refill_rate: f64) -> Self {
        if refill_rate <= 0.0 {
            panic!("refill_rate cannot be 0 or lower");
        }

        Self {
            capacity,
            refill_rate,
            buckets: Mutex::new(HashMap::new()),
        }
    }
}

impl RateLimiter for TokenBucket {
    fn check(&self, key: &str, now: Instant) -> Decision {
        let mut buckets = self.buckets.lock().unwrap();
        let capacity = f64::from(self.capacity);

        let bucket = buckets.entry(key.to_owned()).or_insert(Bucket {
            tokens: capacity,
            last_refill: now,
        });

        let elapsed = now
            .saturating_duration_since(bucket.last_refill)
            .as_secs_f64();
        bucket.tokens = (bucket.tokens + elapsed * self.refill_rate).min(capacity);
        bucket.last_refill = now;

        if bucket.tokens >= 1.0 {
            bucket.tokens -= 1.0;
            Decision::Allowed {
                remaining: bucket.tokens as u32,
            }
        } else {
            let missing = 1.0 - bucket.tokens;
            Decision::Limited {
                retry_after: Duration::from_secs_f64(missing / self.refill_rate),
            }
        }
    }

    fn clean(&self, now: Instant) {
        let mut buckets = self.buckets.lock().unwrap();
        let capacity = f64::from(self.capacity);
        buckets.retain(|_, bucket| {
            let idle = now.saturating_duration_since(bucket.last_refill);
            if idle < IDLE_TIMEOUT {
                return true;
            }
            let tokens = (bucket.tokens + idle.as_secs_f64() * self.refill_rate).min(capacity);
            tokens < capacity
        });
    }
}

// Sliding window rate limiter

struct Log {
    entries: VecDeque<Instant>,
    last_seen: Instant,
}

pub struct SlidingLog {
    limit: u32,
    window: Duration,
    logs: Mutex<HashMap<String, Log>>,
}

impl SlidingLog {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            logs: Mutex::new(HashMap::new()),
        }
    }
}

impl RateLimiter for SlidingLog {
    fn check(&self, key: &str, now: Instant) -> Decision {
        let mut logs = self.logs.lock().unwrap();
        let log = logs.entry(key.to_owned()).or_insert(Log {
            entries: VecDeque::new(),
            last_seen: now,
        });
        log.last_seen = now;

        while let Some(&oldest) = log.entries.front() {
            if now.duration_since(oldest) < self.window {
                break;
            }
            log.entries.pop_front();
        }

        if log.entries.len() < self.limit as usize {
            log.entries.push_back(now);
            Decision::Allowed {
                remaining: self.limit - log.entries.len() as u32,
            }
        } else {
            let retry_after = log.entries.front().map_or(self.window, |&oldest| {
                self.window.saturating_sub(now.duration_since(oldest))
            });
            Decision::Limited { retry_after }
        }
    }

    fn clean(&self, now: Instant) {
        let mut logs = self.logs.lock().unwrap();
        logs.retain(|_, log| {
            now.saturating_duration_since(log.last_seen) < IDLE_TIMEOUT
                || log
                    .entries
                    .back()
                    .is_some_and(|&newest| now.saturating_duration_since(newest) < self.window)
        });
    }
}

// Sliding window counter rate limiter

struct CounterWindow {
    started: Instant,
    prev_count: u32,
    current_count: u32,
    last_seen: Instant,
}

pub struct SlidingCounter {
    limit: u32,
    window: Duration,
    windows: Mutex<HashMap<String, CounterWindow>>,
}

impl SlidingCounter {
    pub fn new(limit: u32, window: Duration) -> Self {
        if window == Duration::ZERO {
            panic!()
        }

        Self {
            limit,
            window,
            windows: Mutex::new(HashMap::new()),
        }
    }
}

impl RateLimiter for SlidingCounter {
    fn check(&self, key: &str, now: Instant) -> Decision {
        let mut windows = self.windows.lock().unwrap();

        let entry = windows.entry(key.to_owned()).or_insert(CounterWindow {
            started: now,
            prev_count: 0,
            current_count: 0,
            last_seen: now,
        });

        let elapsed = now.saturating_duration_since(entry.started);
        if elapsed >= self.window {
            let windows_passed = elapsed.as_nanos() / self.window.as_nanos();
            entry.prev_count = if windows_passed == 1 {
                entry.current_count
            } else {
                0
            };
            entry.current_count = 0;
            entry.started += self.window * windows_passed as u32;
            entry.last_seen = now;
        }

        let elapsed = now.saturating_duration_since(entry.started);
        let fraction = elapsed.as_secs_f64() / self.window.as_secs_f64();
        let weighted_prev = f64::from(entry.prev_count) * (1.0 - fraction);
        let estimated = weighted_prev + f64::from(entry.current_count);
        let limit = f64::from(self.limit);

        if estimated < limit {
            entry.current_count += 1;
            entry.last_seen = now;
            Decision::Allowed {
                remaining: (limit - estimated - 1.0).max(0.0).floor() as u32,
            }
        } else {
            let retry_after = if entry.current_count >= self.limit {
                self.window - elapsed
            } else {
                let fraction =
                    1.0 - f64::from(self.limit - entry.current_count) / f64::from(entry.prev_count);
                self.window.mul_f64(fraction) - elapsed
            };
            entry.last_seen = now;
            Decision::Limited {
                retry_after: retry_after + Duration::from_nanos(1),
            }
        }
    }

    fn clean(&self, now: Instant) {
        let mut windows = self.windows.lock().unwrap();
        let state_lifetime = self.window.saturating_mul(2);
        windows.retain(|_, window| {
            now.saturating_duration_since(window.last_seen) < IDLE_TIMEOUT
                || now.saturating_duration_since(window.started) < state_lifetime
        });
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
    fn keys_are_independent_fixed_window() {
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

    #[test]
    fn sliding_log_counts_down_then_limits() {
        let limiter = SlidingLog::new(2, WINDOW);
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
    fn sliding_log_expires_oldest_entry_exactly_at_window() {
        let limiter = SlidingLog::new(1, WINDOW);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });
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
    fn sliding_log_limits_traffic() {
        let limiter = SlidingLog::new(60, Duration::from_secs(60));
        let t0 = Instant::now();

        let at_59s = t0 + Duration::from_secs(59);
        let at_60s = t0 + Duration::from_secs(60);

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 59 });
        for request in 1..=59 {
            assert_eq!(
                limiter.check("a", at_59s),
                Decision::Allowed {
                    remaining: 59 - request
                },
                "request {request} at 59s"
            );
        }

        assert_eq!(
            limiter.check("a", at_60s),
            Decision::Allowed { remaining: 0 }
        );
        for request in 2..=60 {
            assert_eq!(
                limiter.check("a", at_60s),
                Decision::Limited {
                    retry_after: Duration::from_secs(59)
                },
                "request {request} at 60s"
            );
        }
    }

    #[test]
    fn sliding_counter_counts_down_then_limits() {
        let limiter = SlidingCounter::new(2, WINDOW);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 1 });
        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });
        assert_eq!(
            limiter.check("a", t0 + Duration::from_secs(4)),
            Decision::Limited {
                retry_after: Duration::from_secs(6) + Duration::from_nanos(1)
            }
        );
    }

    #[test]
    fn sliding_counter_weights_previous_window() {
        let limiter = SlidingCounter::new(4, WINDOW);
        let t0 = Instant::now();

        for request in 1..=4 {
            assert_eq!(
                limiter.check("a", t0),
                Decision::Allowed {
                    remaining: 4 - request
                }
            );
        }

        assert_eq!(
            limiter.check("a", t0 + WINDOW),
            Decision::Limited {
                retry_after: Duration::from_nanos(1)
            }
        );
        assert_eq!(
            limiter.check("a", t0 + Duration::from_secs(15)),
            Decision::Allowed { remaining: 1 }
        );
        assert_eq!(
            limiter.check("a", t0 + Duration::from_secs(15)),
            Decision::Allowed { remaining: 0 }
        );
        assert_eq!(
            limiter.check("a", t0 + Duration::from_secs(15)),
            Decision::Limited {
                retry_after: Duration::from_nanos(1)
            }
        );
    }

    #[test]
    fn sliding_counter_clears_counts_after_two_idle_windows() {
        let limiter = SlidingCounter::new(2, WINDOW);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 1 });
        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });

        let after_two_windows = t0 + WINDOW * 2;
        assert_eq!(
            limiter.check("a", after_two_windows),
            Decision::Allowed { remaining: 1 }
        );
        assert_eq!(
            limiter.check("a", after_two_windows),
            Decision::Allowed { remaining: 0 }
        );
    }

    #[test]
    fn sliding_counter_limits_traffic() {
        let limiter = SlidingCounter::new(60, Duration::from_secs(60));
        let t0 = Instant::now();

        let at_59s = t0 + Duration::from_secs(59);
        let at_60s = t0 + Duration::from_secs(60);
        let at_61s = t0 + Duration::from_secs(61);

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 59 });
        for request in 1..=59 {
            assert_eq!(
                limiter.check("a", at_59s),
                Decision::Allowed {
                    remaining: 59 - request
                },
                "request {request} at 59s"
            );
        }

        for request in 1..=60 {
            assert_eq!(
                limiter.check("a", at_60s),
                Decision::Limited {
                    retry_after: Duration::from_nanos(1)
                },
                "request {request} at 60s"
            );
        }

        assert_eq!(
            limiter.check("a", at_61s),
            Decision::Allowed { remaining: 0 }
        );
        assert_eq!(
            limiter.check("a", at_61s),
            Decision::Limited {
                retry_after: Duration::from_nanos(1)
            }
        );
    }

    #[test]
    fn sliding_counter_does_not_reset_exactly_at_boundary() {
        let limiter = SlidingCounter::new(1, WINDOW);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });
        assert_eq!(
            limiter.check("a", t0 + WINDOW - Duration::from_millis(1)),
            Decision::Limited {
                retry_after: Duration::from_millis(1) + Duration::from_nanos(1)
            }
        );
        assert_eq!(
            limiter.check("a", t0 + WINDOW),
            Decision::Limited {
                retry_after: Duration::from_nanos(1)
            }
        );
        assert_eq!(
            limiter.check("a", t0 + WINDOW + Duration::from_millis(1)),
            Decision::Allowed { remaining: 0 }
        );
    }

    #[test]
    fn keys_are_independent_sliding_counter() {
        let limiter = SlidingCounter::new(1, WINDOW);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });
        assert_eq!(limiter.check("b", t0), Decision::Allowed { remaining: 0 });
    }

    #[test]
    fn sliding_counter_floors_fractional_remaining() {
        let limiter = SlidingCounter::new(4, WINDOW);
        let t0 = Instant::now();

        for request in 1..=3 {
            assert_eq!(
                limiter.check("a", t0),
                Decision::Allowed {
                    remaining: 4 - request
                }
            );
        }

        let at_15s = t0 + Duration::from_secs(15);
        assert_eq!(
            limiter.check("a", at_15s),
            Decision::Allowed { remaining: 1 }
        );
        assert_eq!(
            limiter.check("a", at_15s),
            Decision::Allowed { remaining: 0 }
        );
        assert_eq!(
            limiter.check("a", at_15s),
            Decision::Allowed { remaining: 0 }
        );
        assert_eq!(
            limiter.check("a", at_15s),
            Decision::Limited {
                retry_after: Duration::from_secs_f64(5.0 / 3.0) + Duration::from_nanos(1)
            }
        );
    }

    #[test]
    fn allows_bursts_then_limits() {
        let limiter = TokenBucket::new(2, 2.0);
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 1 });
        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });
        assert_eq!(
            limiter.check("a", t0),
            Decision::Limited {
                retry_after: Duration::from_millis(500)
            }
        );
    }

    #[test]
    fn keeps_partial_tokens_when_limited() {
        let limiter = TokenBucket::new(1, 2.0);
        let t0 = Instant::now();
        limiter.check("a", t0);

        assert_eq!(
            limiter.check("a", t0 + Duration::from_millis(125)),
            Decision::Limited {
                retry_after: Duration::from_millis(375)
            }
        );
        assert_eq!(
            limiter.check("a", t0 + Duration::from_millis(375)),
            Decision::Limited {
                retry_after: Duration::from_millis(125)
            }
        );
        assert_eq!(
            limiter.check("a", t0 + Duration::from_millis(500)),
            Decision::Allowed { remaining: 0 }
        );
    }

    #[test]
    fn never_exceeds_capacity() {
        let limiter = TokenBucket::new(2, 2.0);
        let t0 = Instant::now();
        limiter.check("a", t0);

        assert_eq!(
            limiter.check("a", t0 + Duration::from_secs(60)),
            Decision::Allowed { remaining: 1 }
        );
    }

    #[test]
    fn keys_are_independent_token_bucket() {
        let limiter = TokenBucket::new(1, 1.0);
        let t0 = Instant::now();
        limiter.check("a", t0);

        assert_eq!(limiter.check("b", t0), Decision::Allowed { remaining: 0 });
    }

    #[test]
    #[should_panic]
    fn dont_allow_zero_or_below_refill_rate() {
        let _ = TokenBucket::new(1, 0.0);
    }

    #[test]
    fn fixed_window_cleanup_keeps_active_window() {
        let limiter = FixedWindow::new(1, Duration::from_secs(30 * 60));
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });

        let after_idle = t0 + IDLE_TIMEOUT + Duration::from_secs(1);
        limiter.clean(after_idle);
        assert!(limiter.windows.lock().unwrap().contains_key("a"));
        assert!(matches!(
            limiter.check("a", after_idle),
            Decision::Limited { .. }
        ));

        limiter.clean(t0 + Duration::from_secs(30 * 60));
        assert!(limiter.windows.lock().unwrap().is_empty());
    }

    #[test]
    fn token_bucket_cleanup_keeps_unrefilled_bucket() {
        let limiter = TokenBucket::new(10, 1.0 / 120.0);
        let t0 = Instant::now();

        for _ in 0..10 {
            assert!(matches!(limiter.check("a", t0), Decision::Allowed { .. }));
        }

        let after_idle = t0 + IDLE_TIMEOUT + Duration::from_secs(60);
        limiter.clean(after_idle);
        assert!(limiter.buckets.lock().unwrap().contains_key("a"));

        assert_eq!(
            limiter.check("a", after_idle),
            Decision::Allowed { remaining: 4 }
        );

        limiter.clean(t0 + Duration::from_secs(22 * 60));
        assert!(limiter.buckets.lock().unwrap().is_empty());
    }

    #[test]
    fn sliding_log_cleanup_keeps_unexpired_entries() {
        let limiter = SlidingLog::new(1, Duration::from_secs(30 * 60));
        let t0 = Instant::now();

        assert_eq!(limiter.check("a", t0), Decision::Allowed { remaining: 0 });

        let after_idle = t0 + IDLE_TIMEOUT + Duration::from_secs(1);
        limiter.clean(after_idle);
        assert!(limiter.logs.lock().unwrap().contains_key("a"));
        assert!(matches!(
            limiter.check("a", after_idle),
            Decision::Limited { .. }
        ));

        limiter.clean(t0 + Duration::from_secs(30 * 60));
        assert!(limiter.logs.lock().unwrap().is_empty());
    }

    #[test]
    fn sliding_counter_cleanup_keeps_weighted_previous_window() {
        let limiter = SlidingCounter::new(4, Duration::from_secs(6 * 60));
        let t0 = Instant::now();

        for request in 1..=4 {
            assert_eq!(
                limiter.check("a", t0),
                Decision::Allowed {
                    remaining: 4 - request
                }
            );
        }

        let after_idle = t0 + IDLE_TIMEOUT + Duration::from_secs(60);
        limiter.clean(after_idle);
        assert!(limiter.windows.lock().unwrap().contains_key("a"));

        assert_eq!(
            limiter.check("a", after_idle),
            Decision::Allowed { remaining: 2 }
        );

        limiter.clean(t0 + Duration::from_secs(21 * 60));
        assert!(limiter.windows.lock().unwrap().is_empty());
    }
}
