use crate::error::LibraryError;
use axum::{
    Json,
    extract::rejection::{JsonRejection, PathRejection, QueryRejection},
    http::StatusCode,
    response::{IntoResponse, Response},
};
use serde_json::json;

pub struct ApiError {
    pub status: StatusCode,
    pub message: String,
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
            | LibraryError::TitleTooLong
            | LibraryError::TooLong(_) => StatusCode::UNPROCESSABLE_ENTITY,
            LibraryError::Json(_) | LibraryError::StorageFailed(_) => {
                StatusCode::INTERNAL_SERVER_ERROR
            }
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
