use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;

use axum::{
    Extension, Router,
    body::Body,
    extract::ConnectInfo,
    http::{HeaderMap, Request, StatusCode, header::RETRY_AFTER},
};
use http_body_util::BodyExt;
use library_api::{FixedWindow, Library, api::router};
use serde_json::{Value, json};
use tower::ServiceExt;

fn app() -> Router {
    app_with_limit(60)
}

/// An app that allows `limit` requests per minute.
fn app_with_limit(limit: u32) -> Router {
    let limiter = Arc::new(FixedWindow::new(limit, Duration::from_secs(60)));
    router(Arc::new(Library::new()), limiter).layer(Extension(ConnectInfo(SocketAddr::from((
        [0, 0, 0, 0],
        1337,
    )))))
}

async fn send_with_headers(
    app: &Router,
    method: &str,
    uri: &str,
    body: String,
) -> (StatusCode, HeaderMap, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header("content-type", "application/json")
        .body(Body::from(body))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    let status = res.status();
    let headers = res.headers().clone();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, headers, json)
}

/// Sends the body as is, so it can be invalid JSON.
async fn send_raw(app: &Router, method: &str, uri: &str, body: String) -> (StatusCode, Value) {
    let (status, _, json) = send_with_headers(app, method, uri, body).await;
    (status, json)
}

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let body = body.map_or_else(String::new, |b| b.to_string());
    send_raw(app, method, uri, body).await
}

/// Asserts the status and the whole JSON body.
async fn check(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    status: StatusCode,
    expected: Value,
) {
    let actual = send(app, method, uri, body).await;
    assert_eq!(actual, (status, expected), "{method} {uri}");
}

async fn check_get(app: &Router, uri: &str, expected: Value) {
    check(app, "GET", uri, None, StatusCode::OK, expected).await;
}

/// Asserts the status and that the `error` message contains `message`.
/// A fragment is enough, since axum's rejection messages are long.
fn assert_error((status, body): (StatusCode, Value), expected: StatusCode, message: &str) {
    assert_eq!(status, expected, "body: {body}");
    let error = body["error"].as_str().unwrap_or_default();
    assert!(error.contains(message), "expected '{message}' in: {body}");
}

async fn check_error(
    app: &Router,
    method: &str,
    uri: &str,
    body: Option<Value>,
    status: StatusCode,
    message: &str,
) {
    assert_error(send(app, method, uri, body).await, status, message);
}

/// Asserts which books (by id, in order) a listing returns, and the total.
async fn check_books(app: &Router, uri: &str, total: usize, ids: &[i64]) {
    let (status, body) = send(app, "GET", uri, None).await;
    assert_eq!(status, StatusCode::OK, "GET {uri}");
    assert_eq!(body["total"], total, "GET {uri}");
    let actual: Vec<i64> = body["books"]
        .as_array()
        .expect("books is an array")
        .iter()
        .map(|book| book["id"].as_i64().unwrap())
        .collect();
    assert_eq!(actual, ids, "GET {uri}");
}

/// Checks a loan body. The dates come from the server clock, so only their format is checked.
fn assert_loan(loan: &Value, id: i64, book_id: i64, member_id: i64, returned: bool) {
    assert_eq!(loan["id"], id, "{loan}");
    assert_eq!(loan["book_id"], book_id, "{loan}");
    assert_eq!(loan["member_id"], member_id, "{loan}");

    let is_date = |v: &Value| {
        v.as_str()
            .is_some_and(|s| s.parse::<jiff::civil::Date>().is_ok())
    };
    assert!(is_date(&loan["lent_date"]), "{loan}");
    if returned {
        assert!(is_date(&loan["returned_on"]), "{loan}");
    } else {
        assert!(loan["returned_on"].is_null(), "{loan}");
    }
}

/// Creates a book or a member and checks the returned id.
async fn create(app: &Router, uri: &str, draft: Value, id: i64) {
    let expected = json!({ "id": id });
    check(app, "POST", uri, Some(draft), StatusCode::CREATED, expected).await;
}

async fn borrow(app: &Router, loan_id: i64, book_id: i64, member_id: i64) {
    let request = json!({ "book_id": book_id, "member_id": member_id });
    let (status, loan) = send(app, "POST", "/loans", Some(request)).await;
    assert_eq!(status, StatusCode::CREATED, "body: {loan}");
    assert_loan(&loan, loan_id, book_id, member_id, false);
}

async fn give_back(app: &Router, loan_id: i64, book_id: i64, member_id: i64) {
    let uri = format!("/loans/{loan_id}/return");
    let (status, loan) = send(app, "POST", &uri, None).await;
    assert_eq!(status, StatusCode::OK, "body: {loan}");
    assert_loan(&loan, loan_id, book_id, member_id, true);
}

#[rustfmt::skip]
fn book(isbn: u64, title: &str, author: &str, language: &str, pages: u32, publisher: &str, genre: &str) -> Value {
    json!({
        "isbn": isbn,
        "title": title,
        "author": author,
        "language": language,
        "page_count": pages,
        "publisher": publisher,
        "genre": genre,
    })
}

#[rustfmt::skip]
fn dune() -> Value {
    book(9780441172719, "Dune", "Frank Herbert", "English", 412, "hachette", "science-fiction")
}

#[rustfmt::skip]
fn emma() -> Value {
    book(9780141439587, "Emma", "Jane Austen", "English", 474, "penguin", "romance")
}

#[rustfmt::skip]
fn library_books() -> [Value; 5] {
    [
        book(9788420666334, "Master and Margarita", "Mikhail Bulgakov", "Russian", 528, "Penguin Classics", "science-fiction"),
        book(9780140449136, "Crime and Punishment", "Fyodor Dostoevsky", "Russian", 671, "Penguin Classics", "mystery"),
        book(9780307474728, "Cien años de soledad", "Gabriel García Márquez", "Spanish", 496, "Vintage Español", "fantasy"),
        book(9780811226752, "The Apple in the Dark", "Clarice Lispector", "Portuguese", 384, "New Directions", "mystery"),
        book(9780143035008, "Anna Karenina", "Leo Tolstoy", "Russian", 864, "Penguin Classics", "romance"),
    ]
}

fn member(email: &str, name: &str) -> Value {
    json!({ "email": email, "name": name })
}

fn ana() -> Value {
    member("ana@example.com", "Ana")
}

fn luis() -> Value {
    member("luis@example.com", "Luis")
}

/// A copy of `object` with one field added or replaced.
fn with(mut object: Value, key: &str, value: impl Into<Value>) -> Value {
    object[key] = value.into();
    object
}

/// A copy of `object` with one field removed.
fn without(mut object: Value, key: &str) -> Value {
    object.as_object_mut().unwrap().remove(key);
    object
}

// health and routing

#[tokio::test]
async fn health() {
    check_get(&app(), "/health", json!({ "status": "ok" })).await;
}

#[tokio::test]
async fn method_without_route() {
    let message = "Method GET not allowed for /members";
    check_error(
        &app(),
        "GET",
        "/members",
        None,
        StatusCode::METHOD_NOT_ALLOWED,
        message,
    )
    .await;
}

// books

#[tokio::test]
async fn create_get_and_list_books() {
    let app = app();
    create(&app, "/books", dune(), 1).await;
    check_get(&app, "/books/1", with(dune(), "id", 1)).await;

    create(&app, "/books", emma(), 2).await;
    let books = [with(dune(), "id", 1), with(emma(), "id", 2)];
    check_get(&app, "/books", json!({ "books": books, "total": 2 })).await;
}

#[tokio::test]
async fn bad_book_ids() {
    let app = app();
    check_error(
        &app,
        "GET",
        "/books/9999",
        None,
        StatusCode::NOT_FOUND,
        "no book with id 9999",
    )
    .await;
    check_error(
        &app,
        "GET",
        "/books/abc",
        None,
        StatusCode::BAD_REQUEST,
        "Cannot parse",
    )
    .await;
}

#[tokio::test]
async fn invalid_book_payloads() {
    let app = app();
    let cases = [
        (
            with(dune(), "genre", "cooking"),
            "'cooking' is not a valid genre",
        ),
        (with(dune(), "title", "  "), "title must not be empty"),
        (
            with(dune(), "page_count", 0),
            "page count must be greater than zero",
        ),
        (without(dune(), "author"), "missing field `author`"),
        (without(dune(), "isbn"), "missing field `isbn`"),
        (
            with(dune(), "isbn", 9780441172718_u64),
            "9780441172718 is not valid",
        ),
        (
            with(dune(), "isbn", 978044117271_u64),
            "978044117271 is not valid",
        ),
        (
            with(dune(), "isbn", "9780441172719"),
            "invalid type: string",
        ),
    ];
    for (payload, message) in cases {
        check_error(
            &app,
            "POST",
            "/books",
            Some(payload),
            StatusCode::UNPROCESSABLE_ENTITY,
            message,
        )
        .await;
    }
    // none of them was stored
    check_books(&app, "/books", 0, &[]).await;
}

#[tokio::test]
async fn malformed_book_json() {
    let response = send_raw(&app(), "POST", "/books", r#"{"isbn":"#.into()).await;
    assert_error(response, StatusCode::BAD_REQUEST, "Failed to parse");
}

#[tokio::test]
async fn update_book() {
    let app = app();
    create(&app, "/books", dune(), 1).await;

    let updated = with(
        with(with(dune(), "id", 1), "page_count", 500),
        "publisher",
        "ace",
    );
    let patch = json!({ "page_count": 500, "publisher": "ace" });
    check(
        &app,
        "PATCH",
        "/books/1",
        Some(patch),
        StatusCode::OK,
        updated.clone(),
    )
    .await;
    check_get(&app, "/books/1", updated.clone()).await;
    check(
        &app,
        "PATCH",
        "/books/1",
        Some(json!({})),
        StatusCode::OK,
        updated.clone(),
    )
    .await;

    let cases = [
        (json!({ "title": "" }), "title must not be empty"),
        (
            json!({ "page_count": 0 }),
            "page count must be greater than zero",
        ),
        (
            json!({ "genre": "cooking" }),
            "'cooking' is not a valid genre",
        ),
    ];
    for (patch, message) in cases {
        check_error(
            &app,
            "PATCH",
            "/books/1",
            Some(patch),
            StatusCode::UNPROCESSABLE_ENTITY,
            message,
        )
        .await;
    }
    // rejected patches change nothing
    check_get(&app, "/books/1", updated).await;

    let patch = json!({ "title": "Nope" });
    check_error(
        &app,
        "PATCH",
        "/books/9999",
        Some(patch),
        StatusCode::NOT_FOUND,
        "no book with id 9999",
    )
    .await;
}

#[tokio::test]
async fn delete_book() {
    let app = app();
    create(&app, "/books", dune(), 1).await;
    create(&app, "/books", emma(), 2).await;

    check(
        &app,
        "DELETE",
        "/books/1",
        None,
        StatusCode::OK,
        with(dune(), "id", 1),
    )
    .await;
    check_error(
        &app,
        "GET",
        "/books/1",
        None,
        StatusCode::NOT_FOUND,
        "no book with id 1",
    )
    .await;
    check_error(
        &app,
        "DELETE",
        "/books/1",
        None,
        StatusCode::NOT_FOUND,
        "no book with id 1",
    )
    .await;

    let books = [with(emma(), "id", 2)];
    check_get(&app, "/books", json!({ "books": books, "total": 1 })).await;
}

// members

#[tokio::test]
async fn create_get_and_delete_members() {
    let app = app();
    create(&app, "/members", ana(), 1).await;
    check_get(&app, "/members/1", with(ana(), "id", 1)).await;
    create(&app, "/members", luis(), 2).await;
    check_get(&app, "/members/2", with(luis(), "id", 2)).await;

    check(
        &app,
        "DELETE",
        "/members/2",
        None,
        StatusCode::OK,
        with(luis(), "id", 2),
    )
    .await;
    check_error(
        &app,
        "GET",
        "/members/2",
        None,
        StatusCode::NOT_FOUND,
        "no member with id 2",
    )
    .await;
}

#[tokio::test]
async fn bad_member_ids() {
    let app = app();
    check_error(
        &app,
        "GET",
        "/members/9999",
        None,
        StatusCode::NOT_FOUND,
        "no member with id 9999",
    )
    .await;
    check_error(
        &app,
        "GET",
        "/members/abc",
        None,
        StatusCode::BAD_REQUEST,
        "Cannot parse",
    )
    .await;
}

#[tokio::test]
async fn invalid_member_payloads() {
    let app = app();
    let cases = [
        (with(ana(), "email", "  "), "email must not be empty"),
        (member("new@example.com", ""), "name must not be empty"),
        (without(ana(), "email"), "missing field `email`"),
        (without(ana(), "name"), "missing field `name`"),
    ];
    for (payload, message) in cases {
        check_error(
            &app,
            "POST",
            "/members",
            Some(payload),
            StatusCode::UNPROCESSABLE_ENTITY,
            message,
        )
        .await;
    }

    let response = send_raw(&app, "POST", "/members", r#"{"email":"#.into()).await;
    assert_error(response, StatusCode::BAD_REQUEST, "Failed to parse");
}

#[tokio::test]
async fn duplicate_emails() {
    let app = app();
    create(&app, "/members", ana(), 1).await;

    for email in ["ana@example.com", "ANA@Example.com", " ana@example.com "] {
        let payload = member(email, "Other Ana");
        check_error(
            &app,
            "POST",
            "/members",
            Some(payload),
            StatusCode::CONFLICT,
            "is already in use",
        )
        .await;
    }
}

// loans

#[tokio::test]
async fn borrow_list_and_return() {
    let app = app();
    create(&app, "/books", dune(), 1).await;
    create(&app, "/members", ana(), 1).await;

    borrow(&app, 1, 1, 1).await;
    check_get(&app, "/members/1/loans", json!([with(dune(), "id", 1)])).await;

    give_back(&app, 1, 1, 1).await;
    check_get(&app, "/members/1/loans", json!([])).await;
}

#[tokio::test]
async fn loaning_same_book_twice_gets_409() {
    let app = app();
    create(&app, "/books", dune(), 1).await;
    create(&app, "/members", ana(), 1).await;
    create(&app, "/members", luis(), 2).await;
    borrow(&app, 1, 1, 1).await;

    let request = json!({ "book_id": 1, "member_id": 2 });
    check_error(
        &app,
        "POST",
        "/loans",
        Some(request),
        StatusCode::CONFLICT,
        "book 1 is already on loan",
    )
    .await;
    check_get(&app, "/members/2/loans", json!([])).await;
}

#[tokio::test]
async fn reject_a_member_fouth_loan() {
    let app = populated_app().await;
    for id in 1..=3 {
        borrow(&app, id, id, 1).await;
    }

    let request = json!({ "book_id": 4, "member_id": 1 });
    check_error(
        &app,
        "POST",
        "/loans",
        Some(request),
        StatusCode::CONFLICT,
        "member 1 already has the maximum number of loans",
    )
    .await;
    check_books(&app, "/books?available=false", 3, &[1, 2, 3]).await;
}

#[tokio::test]
async fn cannot_return_a_loan_twice() {
    let app = app();
    create(&app, "/books", dune(), 1).await;
    create(&app, "/members", ana(), 1).await;
    borrow(&app, 1, 1, 1).await;
    give_back(&app, 1, 1, 1).await;

    check_error(
        &app,
        "POST",
        "/loans/1/return",
        None,
        StatusCode::CONFLICT,
        "loan 1 was already returned",
    )
    .await;
}

#[tokio::test]
async fn returning_a_loan_that_doesnt_exist() {
    check_error(
        &app(),
        "POST",
        "/loans/9999/return",
        None,
        StatusCode::NOT_FOUND,
        "no loan with id 9999",
    )
    .await;
}

#[tokio::test]
async fn borrowing_a_missing_book() {
    let app = app();
    create(&app, "/members", ana(), 1).await;

    let request = json!({ "book_id": 9999, "member_id": 1 });
    check_error(
        &app,
        "POST",
        "/loans",
        Some(request),
        StatusCode::NOT_FOUND,
        "no book with id 9999",
    )
    .await;
    check_get(&app, "/members/1/loans", json!([])).await;
}

#[tokio::test]
async fn cannot_delete_a_member_with_active_loan() {
    let app = app();
    create(&app, "/books", dune(), 1).await;
    create(&app, "/members", ana(), 1).await;
    borrow(&app, 1, 1, 1).await;

    check_error(
        &app,
        "DELETE",
        "/members/1",
        None,
        StatusCode::CONFLICT,
        "member 1 still has books on loan",
    )
    .await;
    check_get(&app, "/members/1", with(ana(), "id", 1)).await;
}

// filters and pagination

/// Books 1 to 5, ids in the order of `library_books`, and Ana as member 1.
async fn populated_app() -> Router {
    let app = app();
    for (id, draft) in (1..).zip(library_books()) {
        create(&app, "/books", draft, id).await;
    }
    create(&app, "/members", ana(), 1).await;
    app
}

#[tokio::test]
async fn filter_by_author() {
    let app = populated_app().await;
    check_books(&app, "/books", 5, &[1, 2, 3, 4, 5]).await;
    check_books(&app, "/books?author=Mikhail%20Bulgakov", 1, &[1]).await;
    check_books(&app, "/books?author=mikhail%20BULGAKOV", 1, &[1]).await;
    check_books(
        &app,
        "/books?author=GABRIEL%20GARC%C3%8DA%20M%C3%81RQUEZ",
        1,
        &[3],
    )
    .await;
    check_books(&app, "/books?author=Nobody", 0, &[]).await;
}

#[tokio::test]
async fn filter_by_availability() {
    let app = populated_app().await;
    borrow(&app, 1, 1, 1).await;

    check_books(&app, "/books?available=true", 4, &[2, 3, 4, 5]).await;
    check_books(&app, "/books?available=false", 1, &[1]).await;
    check_books(
        &app,
        "/books?author=Mikhail%20Bulgakov&available=false",
        1,
        &[1],
    )
    .await;
    check_books(
        &app,
        "/books?author=Mikhail%20Bulgakov&available=true",
        0,
        &[],
    )
    .await;

    give_back(&app, 1, 1, 1).await;
    check_books(&app, "/books?available=false", 0, &[]).await;

    let message = "not `true` or `false`";
    check_error(
        &app,
        "GET",
        "/books?available=maybe",
        None,
        StatusCode::BAD_REQUEST,
        message,
    )
    .await;
}

#[tokio::test]
async fn pagination() {
    let app = populated_app().await;
    check_books(&app, "/books?per_page=4", 5, &[1, 2, 3, 4]).await;
    check_books(&app, "/books?page=2&per_page=4", 5, &[5]).await;
    check_books(&app, "/books?page=99", 5, &[]).await;
    check_books(&app, "/books?page=0", 5, &[1, 2, 3, 4, 5]).await;
    check_books(&app, "/books?per_page=0", 5, &[1]).await;
    check_error(
        &app,
        "GET",
        "/books?page=abc",
        None,
        StatusCode::BAD_REQUEST,
        "invalid digit",
    )
    .await;
}

// rate limit

#[tokio::test]
async fn over_the_rate_limit() {
    let app = app_with_limit(2);
    for _ in 0..2 {
        check_books(&app, "/books", 0, &[]).await;
    }

    let (status, headers, body) = send_with_headers(&app, "GET", "/books", String::new()).await;
    assert_error(
        (status, body),
        StatusCode::TOO_MANY_REQUESTS,
        "too many requests",
    );

    let retry_after: u64 = headers
        .get(RETRY_AFTER)
        .expect("a Retry-After header")
        .to_str()
        .unwrap()
        .parse()
        .expect("Retry-After is in whole seconds");
    assert!((1..=60).contains(&retry_after), "got {retry_after}");

    // health is not rate limited
    check_get(&app, "/health", json!({ "status": "ok" })).await;
}
