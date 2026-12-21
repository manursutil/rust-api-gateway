use std::{env::VarError, sync::Arc};

use axum::{
    Json, Router,
    extract::{Path, State},
    http::StatusCode,
    routing::{get, post},
};
use library_api::{Book, BookDraft, Library, LibraryError};
use serde_json::{Value, json};

#[tokio::main]
async fn main() {
    let port = match std::env::var("PORT") {
        Ok(port) => port
            .parse::<u16>()
            .expect("PORT must be a number from 0 to 65535"),
        Err(VarError::NotPresent) => 3000,
        Err(VarError::NotUnicode(_)) => panic!("PORT must be a number from 0 to 65535"),
    };

    let library = Arc::new(Library::new());

    let app = Router::new()
        .route("/health", get(health))
        .route("/books", post(add_book))
        .route("/books/{id}", get(get_book_by_id))
        .with_state(library);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn add_book(
    State(library): State<Arc<Library>>,
    Json(draft): Json<BookDraft>,
) -> Result<(StatusCode, Json<Value>), (StatusCode, Json<Value>)> {
    match library.add(draft) {
        Ok(id) => Ok((StatusCode::CREATED, Json(json!({ "id": id })))),
        Err(e) => {
            let status = match e {
                LibraryError::Json(_) => StatusCode::INTERNAL_SERVER_ERROR,
                _ => StatusCode::UNPROCESSABLE_ENTITY,
            };
            Err((status, Json(json!({ "error": e.to_string() }))))
        }
    }
}

async fn get_book_by_id(
    State(library): State<Arc<Library>>,
    Path(id): Path<i64>,
) -> Result<Json<Book>, StatusCode> {
    library.get(id).map(Json).ok_or(StatusCode::NOT_FOUND)
}
