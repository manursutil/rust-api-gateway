use std::collections::HashSet;

use crate::SharedStore;
use crate::book::{Book, BookDraft, BookPatch};
use crate::error::LibraryError;
use crate::loan::{Loan, LoanRequest};
use crate::member::{Member, MemberDraft};

use axum::{
    Json,
    extract::State,
    http::{Method, StatusCode, Uri},
};
use jiff::ZonedDateTime;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{
    error::ApiError,
    extract::{ApiJson, ApiPath, ApiQuery},
};

#[derive(Deserialize)]
pub struct BookFilters {
    author: Option<String>,
    available: Option<bool>,
}

#[derive(Deserialize)]
pub struct Pagination {
    page: Option<usize>,
    per_page: Option<usize>,
}

#[derive(Serialize)]
pub struct GetBookJsonFormat {
    books: Vec<Book>,
    total: usize,
}

pub async fn fallback(uri: Uri) -> ApiError {
    ApiError {
        status: StatusCode::NOT_FOUND,
        message: format!("No route for {}", uri.path()),
    }
}

pub async fn method_not_allowed(method: Method, uri: Uri) -> ApiError {
    ApiError {
        status: StatusCode::METHOD_NOT_ALLOWED,
        message: format!("Method {method} not allowed for {}", uri.path()),
    }
}

pub async fn health() -> Json<Value> {
    Json(json!({ "status": "ok" }))
}

pub async fn add_book(
    State(library): State<SharedStore>,
    ApiJson(draft): ApiJson<BookDraft>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let id = library.add_book(draft).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn get_book_by_id(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Book>, ApiError> {
    let book = library
        .get_book(id)
        .await?
        .ok_or(LibraryError::BookNotFound(id))?;
    Ok(Json(book))
}

pub async fn get_all_books(
    State(library): State<SharedStore>,
    ApiQuery(filters): ApiQuery<BookFilters>,
    ApiQuery(pagination): ApiQuery<Pagination>,
) -> Result<Json<GetBookJsonFormat>, ApiError> {
    let books = library.get_all_books().await?;

    // Only needed when filtering by availability.
    let available_ids: HashSet<i64> = if filters.available.is_some() {
        library
            .get_available_book_ids()
            .await?
            .into_iter()
            .collect()
    } else {
        HashSet::new()
    };

    Ok(Json(filter_and_paginate(
        books,
        &filters,
        &pagination,
        |id| available_ids.contains(&id),
    )))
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

pub async fn update_book(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
    ApiJson(patch): ApiJson<BookPatch>,
) -> Result<Json<Book>, ApiError> {
    Ok(Json(library.update_book(id, patch).await?))
}

pub async fn delete_book(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Book>, ApiError> {
    Ok(Json(library.delete_book(id).await?))
}

pub async fn add_member(
    State(library): State<SharedStore>,
    ApiJson(draft): ApiJson<MemberDraft>,
) -> Result<(StatusCode, Json<Value>), ApiError> {
    let id = library.add_member(draft).await?;
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

pub async fn get_member_by_id(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Member>, ApiError> {
    let member = library
        .get_member(id)
        .await?
        .ok_or(LibraryError::MemberNotFound(id))?;
    Ok(Json(member))
}

pub async fn delete_member(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Member>, ApiError> {
    Ok(Json(library.delete_member(id).await?))
}

/// The books a member currently has on loan.
pub async fn get_member_loans(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Vec<Book>>, ApiError> {
    Ok(Json(library.loans_of(id).await?))
}

pub async fn loan_book(
    State(library): State<SharedStore>,
    ApiJson(request): ApiJson<LoanRequest>,
) -> Result<(StatusCode, Json<Loan>), ApiError> {
    let loan = library
        .loan(
            request.book_id,
            request.member_id,
            ZonedDateTime::now().date(),
        )
        .await?;
    Ok((StatusCode::CREATED, Json(loan)))
}

pub async fn return_loan(
    State(library): State<SharedStore>,
    ApiPath(id): ApiPath<i64>,
) -> Result<Json<Loan>, ApiError> {
    Ok(Json(
        library.return_loan(id, ZonedDateTime::now().date()).await?,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::genre::Genre;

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
