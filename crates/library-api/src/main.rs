use std::{env::VarError, sync::Arc};

use axum::{
    Json, Router,
    extract::{
        FromRequest, FromRequestParts, Path, Query, State,
        rejection::{JsonRejection, PathRejection, QueryRejection},
    },
    http::{Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use jiff::Zoned;
use library_api::{
    Book, BookDraft, BookPatch, Library, LibraryError, Loan, LoanRequest, Member, MemberDraft,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

struct ApiError {
    status: StatusCode,
    message: String,
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<LibraryError> for ApiError {
    fn from(value: LibraryError) -> Self {
        let status = match &value {
            LibraryError::BookNotFound(_)
            | LibraryError::MemberNotFound(_)
            | LibraryError::LoanNotFound(_) => StatusCode::NOT_FOUND,
            LibraryError::BookAlreadyLoaned(_)
            | LibraryError::LoanAlreadyReturned(_)
            | LibraryError::LoanLimitReached(_)
            | LibraryError::MemberHasLoans(_)
            | LibraryError::EmailAlreadyUsed(_) => StatusCode::CONFLICT,
            LibraryError::InvalidGenre(_)
            | LibraryError::EmptyField(_)
            | LibraryError::InvalidPageCount
            | LibraryError::InvalidIsbn(_)
            | LibraryError::TitleTooLong => StatusCode::UNPROCESSABLE_ENTITY,
            LibraryError::Json(_) => StatusCode::INTERNAL_SERVER_ERROR,
        };
        let message = if status == StatusCode::INTERNAL_SERVER_ERROR {
            eprintln!("internal error: {value}");
            "internal server error".to_string()
        } else {
            value.to_string()
        };

        Self { status, message }
    }
}

impl From<JsonRejection> for ApiError {
    fn from(rejection: JsonRejection) -> Self {
        Self {
            status: rejection.status(),
            message: rejection.body_text(),
        }
    }
}

impl From<PathRejection> for ApiError {
    fn from(rejection: PathRejection) -> Self {
        Self {
            status: rejection.status(),
            message: rejection.body_text(),
        }
    }
}

impl From<QueryRejection> for ApiError {
    fn from(rejection: QueryRejection) -> Self {
        Self {
            status: rejection.status(),
            message: rejection.body_text(),
        }
    }
}

/// Like `Json`, but rejects with an `ApiError`.
#[derive(FromRequest)]
#[from_request(via(Json), rejection(ApiError))]
struct ApiJson<T>(T);

/// Like `Path`, but rejects with an `ApiError`.
#[derive(FromRequestParts)]
#[from_request(via(Path), rejection(ApiError))]
struct ApiPath<T>(T);

/// Like `Query`, but rejects with an `ApiError`.
#[derive(FromRequestParts)]
#[from_request(via(Query), rejection(ApiError))]
struct ApiQuery<T>(T);

#[derive(Deserialize)]
struct BookFilters {
    author: Option<String>,
    available: Option<bool>,
}

#[derive(Deserialize)]
struct Pagination {
    page: Option<usize>,
    per_page: Option<usize>,
}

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
        .with_state(library);

    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .unwrap();

    axum::serve(listener, app).await.unwrap();
}

async fn fallback(uri: Uri) -> ApiError {
    ApiError {
        status: StatusCode::NOT_FOUND,
        message: format!("No route for {}", uri.path()),
    }
}

async fn method_not_allowed(method: Method, uri: Uri) -> ApiError {
    ApiError {
        status: StatusCode::METHOD_NOT_ALLOWED,
        message: format!("Method {method} not allowed for {}", uri.path()),
    }
}

async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

async fn add_book(
    State(library): State<Arc<Library>>,
    ApiJson(draft): ApiJson<BookDraft>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let id = library.add_book(draft)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

async fn get_book_by_id(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Book>, ApiError> {
    let book = library.get_book(id).ok_or(LibraryError::BookNotFound(id))?;
    Ok(Json(book))
}

#[derive(Serialize)]
struct GetBookJsonFormat {
    books: Vec<Book>,
    total: usize,
}

fn filter_and_paginate(
    mut books: Vec<Book>,
    filters: &BookFilters,
    pagination: &Pagination,
    is_available: impl Fn(i64) -> bool,
) -> GetBookJsonFormat {
    if let Some(author) = &filters.author {
        let author = author.to_lowercase();
        books.retain(|book| book.author.to_lowercase() == author);
    }
    if let Some(available) = filters.available {
        books.retain(|book| is_available(book.id) == available);
    }

    let page = pagination.page.unwrap_or(1).max(1);
    let limit = pagination.per_page.unwrap_or(10).clamp(1, 100);
    let offset = (page - 1).saturating_mul(limit);

    let total = books.len();
    let books = books.into_iter().skip(offset).take(limit).collect();

    GetBookJsonFormat { books, total }
}

async fn get_all_books(
    State(library): State<Arc<Library>>,
    ApiQuery(filters): ApiQuery<BookFilters>,
    ApiQuery(pagination): ApiQuery<Pagination>,
) -> Json<GetBookJsonFormat> {
    Json(filter_and_paginate(
        library.get_all_books(),
        &filters,
        &pagination,
        |id| library.is_book_available(id),
    ))
}

async fn update_book(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(patch): ApiJson<BookPatch>,
) -> Result<Json<Book>, ApiError> {
    Ok(Json(library.update_book(id, patch)?))
}

async fn delete_book(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Book>, ApiError> {
    Ok(Json(library.delete_book(id)?))
}

async fn add_member(
    State(library): State<Arc<Library>>,
    ApiJson(draft): ApiJson<MemberDraft>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let id = library.add_member(draft)?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

async fn get_member_by_id(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Member>, ApiError> {
    let member = library
        .get_member(id)
        .ok_or(LibraryError::MemberNotFound(id))?;
    Ok(Json(member))
}

async fn delete_member(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Member>, ApiError> {
    Ok(Json(library.delete_member(id)?))
}

async fn loan_book(
    State(library): State<Arc<Library>>,
    ApiJson(request): ApiJson<LoanRequest>,
) -> Result<(StatusCode, Json<Loan>), ApiError> {
    let loan = library.loan(request.book_id, request.member_id, Zoned::now().date())?;
    Ok((StatusCode::CREATED, Json(loan)))
}

async fn return_loan(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Loan>, ApiError> {
    Ok(Json(library.return_loan(id, Zoned::now().date())?))
}

/// The books a member currently has on loan.
async fn get_member_loans(
    State(library): State<Arc<Library>>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Vec<Book>>, ApiError> {
    Ok(Json(library.loans_of(id)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    use library_api::Genre;

    fn run(
        author: Option<&str>,
        available: Option<bool>,
        page: Option<usize>,
        per_page: Option<usize>,
    ) -> (usize, Vec<i64>) {
        let authors = [
            "Jane Austen",
            "Frank Herbert",
            "Mikhail Bulgakov",
            "Fyodor Dostoevsky",
            "Gabriel García Márquez",
            "Leo Tolstoy",
        ];
        let books = (1..)
            .zip(authors)
            .map(|(id, author)| Book {
                id,
                isbn: 9_780_441_172_719,
                title: "Title".to_string(),
                author: author.to_string(),
                language: "English".to_string(),
                page_count: 100,
                publisher: "Publisher".to_string(),
                genre: Genre::Mystery,
            })
            .collect();
        let filters = BookFilters {
            author: author.map(String::from),
            available,
        };
        let pagination = Pagination { page, per_page };

        let result = filter_and_paginate(books, &filters, &pagination, |id| id != 3);

        (result.total, result.books.iter().map(|b| b.id).collect())
    }

    #[test]
    fn filters_by_author() {
        let by = |author| run(Some(author), None, None, None);

        assert_eq!(by("Mikhail Bulgakov"), (1, vec![3]));
        assert_eq!(by("mikhail BULGAKOV"), (1, vec![3]));
        assert_eq!(by("GABRIEL GARCÍA MÁRQUEZ"), (1, vec![5]));
        assert_eq!(by("Nobody"), (0, vec![]));
    }

    #[test]
    fn filters_by_availability() {
        let author = Some("Mikhail Bulgakov");

        assert_eq!(run(None, Some(true), None, None), (5, vec![1, 2, 4, 5, 6]));
        assert_eq!(run(None, Some(false), None, None), (1, vec![3]));
        assert_eq!(run(author, Some(false), None, None), (1, vec![3]));
        assert_eq!(run(author, Some(true), None, None), (0, vec![]));
    }

    #[test]
    fn paginates() {
        let page = |page, per_page| run(None, None, page, per_page);
        let all = vec![1, 2, 3, 4, 5, 6];

        assert_eq!(page(None, None), (6, all.clone()));
        assert_eq!(page(None, Some(4)), (6, vec![1, 2, 3, 4]));
        assert_eq!(page(Some(2), Some(4)), (6, vec![5, 6]));
        assert_eq!(page(Some(99), None), (6, vec![]));
        assert_eq!(page(Some(0), None), (6, all));
        assert_eq!(page(None, Some(0)), (6, vec![1]));
    }
}
