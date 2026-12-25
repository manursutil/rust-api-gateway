use jiff::civil::Date;
use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;

const LOAN_DAYS: i32 = 15; // day 15 does NOT count as overdue

/// A book lent to a member. Kept after the return as history.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, FromRow)]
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

    pub fn is_overdue(&self, today: Date) -> bool {
        if self.returned_on.is_some() {
            return false;
        }
        let span = self.lent_date.until(today).unwrap();
        span.get_days() > LOAN_DAYS
    }
}

/// Body of `POST /loans`.
#[derive(Debug, Deserialize)]
pub struct LoanRequest {
    pub book_id: i64,
    pub member_id: i64,
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;

    /// Open loan lent on 2027-01-01.
    fn open_loan() -> Loan {
        Loan {
            id: 1,
            book_id: 1,
            member_id: 1,
            lent_date: date(2027, 1, 1),
            returned_on: None,
        }
    }

    #[test]
    fn not_overdue_on_day_14() {
        assert!(!open_loan().is_overdue(date(2027, 1, 15)));
    }

    #[test]
    fn not_overdue_on_day_15() {
        // The last allowed day.
        assert!(!open_loan().is_overdue(date(2027, 1, 16)));
    }

    #[test]
    fn overdue_on_day_16() {
        assert!(open_loan().is_overdue(date(2027, 1, 17)));
    }

    #[test]
    fn returned_loan_is_not_overdue() {
        let loan = Loan {
            returned_on: Some(date(2027, 1, 20)),
            ..open_loan()
        };
        assert!(!loan.is_overdue(date(2027, 3, 1)));
    }
}
