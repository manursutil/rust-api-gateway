use std::sync::Arc;

use crate::store::Library;
use axum::{
    Router,
    routing::{get, post},
};
use tower_http::trace::TraceLayer;

use super::handlers::*;

pub fn router(library: Arc<Library>) -> Router {
    Router::new()
        .route("/health", get(health))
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
        .fallback(fallback)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(TraceLayer::new_for_http())
        .with_state(library)
}
