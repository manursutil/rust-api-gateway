use jiff::civil::Date;
use serde::{Deserialize, Serialize};

/// A book lent to a member. Kept after the return as history.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Loan {
    pub id: i64,
    pub book_id: i64,
    pub member_id: i64,
    pub lent_date: Date,
    /// `None` means the book is still out.
    pub returned_on: Option<Date>,
}

impl Loan {
    /// Whether the book has not been returned yet.
    pub fn is_open(&self) -> bool {
        self.returned_on.is_none()
    }
}

/// Body of `POST /loans`.
#[derive(Debug, Deserialize)]
pub struct LoanRequest {
    pub book_id: i64,
    pub member_id: i64,
}
