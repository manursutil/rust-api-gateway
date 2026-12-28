use axum::{
    extract::{ConnectInfo, Request, State},
    http::{StatusCode, header::RETRY_AFTER},
    middleware::Next,
    response::{IntoResponse, Response},
};
use ratelimit::{Decision, RateLimiter};

use std::{
    net::SocketAddr,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::api::error::ApiError;

pub(super) async fn fixed_window_rate_limiter(
    State(limiter): State<Arc<dyn RateLimiter>>,
    ConnectInfo(addr): ConnectInfo<SocketAddr>,
    request: Request,
    next: Next,
) -> Response {
    let decision = limiter.check(&addr.ip().to_string(), Instant::now());
    match decision {
        Decision::Allowed { remaining: _ } => next.run(request).await,
        Decision::Limited { retry_after } => (
            [(RETRY_AFTER, get_retry_seconds(retry_after).to_string())],
            ApiError {
                status: StatusCode::TOO_MANY_REQUESTS,
                message: String::from("too many requests"),
            },
        )
            .into_response(),
    }
}

fn get_retry_seconds(retry_after: Duration) -> u64 {
    if retry_after.as_nanos() % 1_000_000_000 == 0 {
        retry_after.as_secs()
    } else {
        retry_after.as_secs() + 1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sub_second_rounds_up_to_one() {
        assert_eq!(get_retry_seconds(Duration::from_millis(200)), 1)
    }

    #[test]
    fn whole_seconds_are_unchanged() {
        assert_eq!(get_retry_seconds(Duration::from_secs(3)), 3)
    }

    #[test]
    fn fractional_seconds_round_up() {
        assert_eq!(get_retry_seconds(Duration::from_millis(3500)), 4)
    }
}
