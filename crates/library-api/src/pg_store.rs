use std::time::Duration;

use async_trait::async_trait;
use jiff::civil::Date;
use sqlx::{PgPool, postgres::PgPoolOptions};

use crate::Book;
use crate::BookDraft;
use crate::BookPatch;
use crate::Loan;
use crate::Member;
use crate::MemberDraft;
use crate::{LibraryStore, error::LibraryError};

pub struct PgStore {
    pool: PgPool,
}

impl PgStore {
    pub async fn new(db_url: &str) -> Result<Self, LibraryError> {
        let pool = PgPoolOptions::new()
            .max_connections(5)
            .acquire_timeout(Duration::from_secs(3))
            .connect(db_url)
            .await?;

        Ok(Self { pool })
    }
}

#[async_trait]
impl LibraryStore for PgStore {
    async fn add_book(&self, draft: BookDraft) -> Result<i64, LibraryError> {
        todo!()
    }

    async fn get_book(&self, id: i64) -> Result<Option<Book>, LibraryError> {
        todo!()
    }

    async fn get_all_books(&self) -> Result<Vec<Book>, LibraryError> {
        todo!()
    }

    async fn update_book(&self, id: i64, patch: BookPatch) -> Result<Book, LibraryError> {
        todo!()
    }

    async fn delete_book(&self, id: i64) -> Result<Book, LibraryError> {
        todo!()
    }

    async fn loan(
        &self,
        book_id: i64,
        member_id: i64,
        now_date: Date,
    ) -> Result<Loan, LibraryError> {
        todo!()
    }

    async fn return_loan(&self, loan_id: i64, now_date: Date) -> Result<Loan, LibraryError> {
        todo!()
    }

    async fn loans_of(&self, member_id: i64) -> Result<Vec<Book>, LibraryError> {
        todo!()
    }

    async fn add_member(&self, draft: MemberDraft) -> Result<i64, LibraryError> {
        todo!()
    }

    async fn get_member(&self, id: i64) -> Result<Option<Member>, LibraryError> {
        todo!()
    }

    async fn delete_member(&self, id: i64) -> Result<Member, LibraryError> {
        todo!()
    }

    async fn get_all_members(&self) -> Result<Vec<Member>, LibraryError> {
        todo!()
    }

    async fn overdue_loans(&self, today: Date) -> Result<Vec<Loan>, LibraryError> {
        todo!()
    }

    async fn get_available_book_ids(&self) -> Result<Vec<i64>, LibraryError> {
        todo!()
    }
}
