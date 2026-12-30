use axum::{
    extract::{ConnectInfo, Request},
    http::{StatusCode, header::RETRY_AFTER},
    response::{IntoResponse, Response},
};
use ratelimit::{Decision, RateLimiter};
use tower::{Layer, Service};

use std::{
    net::SocketAddr,
    pin::Pin,
    sync::Arc,
    time::{Duration, Instant},
};

use crate::api::error::ApiError;

// pub(super) async fn fixed_window_rate_limiter(
//     State(limiter): State<Arc<dyn RateLimiter>>,
//     ConnectInfo(addr): ConnectInfo<SocketAddr>,
//     request: Request,
//     next: Next,
// ) -> Response {
//     let decision = limiter.check(&addr.ip().to_string(), Instant::now());
//     match decision {
//         Decision::Allowed { remaining: _ } => next.run(request).await,
//         Decision::Limited { retry_after } => (
//             [(RETRY_AFTER, get_retry_seconds(retry_after).to_string())],
//             ApiError {
//                 status: StatusCode::TOO_MANY_REQUESTS,
//                 message: String::from("too many requests"),
//             },
//         )
//             .into_response(),
//     }
// }

fn get_retry_seconds(retry_after: Duration) -> u64 {
    if retry_after.as_nanos() % 1_000_000_000 == 0 {
        retry_after.as_secs()
    } else {
        retry_after.as_secs() + 1
    }
}

#[derive(Clone)]
pub struct RateLimitLayer {
    limiter: Arc<dyn RateLimiter>,
}

impl RateLimitLayer {
    pub fn new(limiter: Arc<dyn RateLimiter>) -> Self {
        Self { limiter }
    }
}

#[derive(Clone)]
pub struct RateLimitService<S> {
    limiter: Arc<dyn RateLimiter>,
    inner: S,
}

impl<S> Layer<S> for RateLimitLayer {
    type Service = RateLimitService<S>;

    fn layer(&self, inner: S) -> Self::Service {
        RateLimitService {
            limiter: self.limiter.clone(),
            inner,
        }
    }
}

impl<S> Service<Request> for RateLimitService<S>
where
    S: Service<Request, Response = Response>,
    S::Future: Send + 'static,
{
    type Response = S::Response;
    type Error = S::Error;
    type Future = Pin<Box<dyn Future<Output = Result<Self::Response, Self::Error>> + Send>>;

    fn poll_ready(
        &mut self,
        cx: &mut std::task::Context<'_>,
    ) -> std::task::Poll<Result<(), Self::Error>> {
        self.inner.poll_ready(cx)
    }

    fn call(&mut self, req: Request) -> Self::Future {
        let addr = req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .expect("could not get addr info");

        let decision = self.limiter.check(&addr.ip().to_string(), Instant::now());
        match decision {
            Decision::Allowed { remaining: _ } => Box::pin(self.inner.call(req)),
            Decision::Limited { retry_after } => Box::pin(async move {
                Ok((
                    [(RETRY_AFTER, get_retry_seconds(retry_after).to_string())],
                    ApiError {
                        status: StatusCode::TOO_MANY_REQUESTS,
                        message: String::from("too many requests"),
                    },
                )
                    .into_response())
            }),
        }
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
