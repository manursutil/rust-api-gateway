use std::sync::Arc;

use axum::{
    Router,
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use library_api::{Library, api::router};
use serde_json::{Value, json};
use tower::ServiceExt;

fn app() -> Router {
    router(Arc::new(Library::new()))
}

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(body.map_or(Body::empty(), |b| Body::from(b.to_string())))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (
        status,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn health_is_ok() {
    let app = app();
    let (status, _) = send(&app, "GET", "/health", None).await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn create_then_get() {
    let app = app();
    let draft = json!({
        "isbn":9780441172719_i64,
        "title":"Dune",
        "author":"Frank Herbert",
        "language":"English",
        "page_count":412,
        "publisher":"hachette",
        "genre":"science-fiction"
    });

    let (status, json) = send(&app, "POST", "/books", Some(draft)).await;
    assert_eq!(status, StatusCode::CREATED);

    let id = json["id"].as_i64().unwrap();

    let (status, book) = send(&app, "GET", &format!("/books/{}", id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(book["id"], id);
    assert_eq!(book["title"], "Dune");
    assert_eq!(book["author"], "Frank Herbert");
}

#[tokio::test]
async fn get_non_existant_book_gets_404() {
    let app = app();
    let id = 999;
    let (status, _) = send(&app, "GET", &format!("/books/{}", id), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn missing_isbn_gets_422() {
    let app = app();
    let draft = json!({
        // "isbn":9780441172719_i64,
        "title":"Dune",
        "author":"Frank Herbert",
        "language":"English",
        "page_count":412,
        "publisher":"hachette",
        "genre":"science-fiction"
    });

    let (status, _) = send(&app, "POST", "/books", Some(draft)).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
}

#[tokio::test]
async fn loaning_same_book_twice_gets_409() {
    let app = app();

    // Add a new book
    let draft = json!({
        "isbn":9780441172719_i64,
        "title":"Dune",
        "author":"Frank Herbert",
        "language":"English",
        "page_count":412,
        "publisher":"hachette",
        "genre":"science-fiction"
    });

    let (status, json) = send(&app, "POST", "/books", Some(draft)).await;
    assert_eq!(status, StatusCode::CREATED);

    let book_id = json["id"].as_i64().unwrap();

    // Check added book is correct
    let (status, book) = send(&app, "GET", &format!("/books/{}", book_id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(book["id"], book_id);
    assert_eq!(book["title"], "Dune");
    assert_eq!(book["author"], "Frank Herbert");

    // Add a new member
    let member_draft = json!({"email":"ana@example.com","name":"Ana"});

    let (status, json) = send(&app, "POST", "/members", Some(member_draft)).await;
    assert_eq!(status, StatusCode::CREATED);

    let first_member_id = json["id"].as_i64().unwrap();

    // Check added member is correct
    let (status, member) = send(&app, "GET", &format!("/members/{}", first_member_id), None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(member["id"], first_member_id);
    assert_eq!(member["name"], "Ana");
    assert_eq!(member["email"], "ana@example.com");

    // Add a second member
    let member_draft = json!({
        "email": "carlos@example.com",
        "name": "Carlos"
    });

    let (status, json) = send(&app, "POST", "/members", Some(member_draft)).await;
    assert_eq!(status, StatusCode::CREATED);

    let second_member_id = json["id"].as_i64().unwrap();

    // Check second member is correct
    let (status, member) = send(&app, "GET", &format!("/members/{}", second_member_id), None).await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(member["id"], second_member_id);
    assert_eq!(member["name"], "Carlos");
    assert_eq!(member["email"], "carlos@example.com");

    // Member 1 borrows the book
    let loan_draft = json!({
        "book_id": book_id,
        "member_id": first_member_id
    });

    let (status, _) = send(&app, "POST", "/loans", Some(loan_draft)).await;
    assert_eq!(status, StatusCode::CREATED);

    // Check member 1 has borrowed the book
    let (status, loans) = send(
        &app,
        "GET",
        &format!("/members/{}/loans", first_member_id),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert_eq!(loans.as_array().unwrap().len(), 1);
    assert_eq!(loans[0]["id"], book_id);

    // Member 2 attempts to borrow the same book
    let loan_draft = json!({
        "book_id": book_id,
        "member_id": second_member_id
    });

    let (status, _) = send(&app, "POST", "/loans", Some(loan_draft)).await;
    assert_eq!(status, StatusCode::CONFLICT);

    // Check member 2 has no loans
    let (status, loans) = send(
        &app,
        "GET",
        &format!("/members/{}/loans", second_member_id),
        None,
    )
    .await;

    assert_eq!(status, StatusCode::OK);
    assert!(loans.as_array().unwrap().is_empty());
}
