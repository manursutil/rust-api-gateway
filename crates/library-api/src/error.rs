use std::fmt;

#[derive(Debug)]
pub enum LibraryError {
    /// The text is not a known genre.
    InvalidGenre(String),
    /// A required text field is empty. Holds the field name.
    EmptyField(&'static str),
    /// A required text field is too long.
    TooLong(&'static str),
    /// The book has zero pages.
    InvalidPageCount,
    /// Book title too long
    TitleTooLong,
    /// Reading or writing JSON failed.
    Json(serde_json::Error),
    /// No book has this id
    BookNotFound(i64),
    /// ISBN is not valid.
    InvalidIsbn(u64),
    /// The book is already on loan.
    BookAlreadyLoaned(i64),
    /// No loan has this id.
    LoanNotFound(i64),
    /// The loan was already closed.
    LoanAlreadyReturned(i64),
    /// The member has the maximum number of open loans.
    LoanLimitReached(i64),
    /// No member has this id.
    MemberNotFound(i64),
    /// The member still has books on loan.
    MemberHasLoans(i64),
    /// Another member already uses this email.
    EmailAlreadyUsed(String),
    /// Database failure
    StorageFailed(sqlx::Error),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGenre(value) => write!(f, "'{value}' is not a valid genre"),
            Self::EmptyField(field) => write!(f, "{field} must not be empty"),
            Self::TooLong(field) => write!(f, "{field} is too long"),
            Self::InvalidPageCount => write!(f, "page count must be greater than zero"),
            Self::TitleTooLong => write!(f, "title must not be longer than 50 bytes"),
            Self::Json(error) => write!(f, "JSON error: {error}"),
            Self::BookNotFound(id) => write!(f, "no book with id {id}"),
            Self::InvalidIsbn(isbn) => write!(f, "{isbn} is not valid"),
            Self::BookAlreadyLoaned(id) => write!(f, "book {id} is already on loan"),
            Self::LoanNotFound(id) => write!(f, "no loan with id {id}"),
            Self::LoanAlreadyReturned(id) => write!(f, "loan {id} was already returned"),
            Self::LoanLimitReached(id) => {
                write!(f, "member {id} already has the maximum number of loans")
            }
            Self::MemberNotFound(id) => write!(f, "no member with id {id}"),
            Self::MemberHasLoans(id) => write!(f, "member {id} still has books on loan"),
            Self::EmailAlreadyUsed(email) => write!(f, "email '{email}' is already in use"),
            Self::StorageFailed(error) => write!(f, "the store failed: {error}"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<serde_json::Error> for LibraryError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

impl From<sqlx::Error> for LibraryError {
    fn from(error: sqlx::Error) -> Self {
        Self::StorageFailed(error)
    }
}
