use std::sync::Arc;

use crate::SharedStore;
use axum::{
    Router, middleware,
    routing::{get, post},
};
use ratelimit::RateLimiter;
use tower_http::trace::TraceLayer;

use super::{handlers::*, middleware::fixed_window_rate_limiter};

pub fn router(library: SharedStore, limiter: Arc<dyn RateLimiter>) -> Router {
    Router::new()
        .route("/books", get(get_all_books).post(add_book))
        .route(
            "/books/{id}",
            get(get_book_by_id).patch(update_book).delete(delete_book),
        )
        .route("/members", post(add_member))
        .route("/members/{id}", get(get_member_by_id).delete(delete_member))
        .route("/members/{id}/loans", get(get_member_loans))
        .route("/loans", post(loan_book))
        .route("/loans/{id}/return", post(return_loan))
        .route_layer(middleware::from_fn_with_state(
            limiter,
            fixed_window_rate_limiter,
        ))
        .route("/health", get(health))
        .fallback(fallback)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(TraceLayer::new_for_http())
        .with_state(library)
}
