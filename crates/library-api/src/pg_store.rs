use std::time::Duration;

use async_trait::async_trait;
use jiff::civil::Date;
use jiff_sqlx::ToSqlx;
use sqlx::{FromRow, PgConnection, PgPool, postgres::PgPoolOptions};

use crate::Book;
use crate::BookDraft;
use crate::BookPatch;
use crate::Genre;
use crate::Loan;
use crate::Member;
use crate::MemberDraft;
use crate::store::MAX_LOANS_PER_MEMBER;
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

        sqlx::migrate!("../../migrations")
            .run(&pool)
            .await
            .map_err(sqlx::Error::from)?;

        Ok(Self { pool })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
struct BookRow {
    id: i64,
    isbn: i64,
    title: String,
    author: String,
    language: String,
    page_count: i64,
    publisher: String,
    genre: String,
}

impl TryFrom<BookRow> for Book {
    type Error = LibraryError;

    fn try_from(row: BookRow) -> Result<Self, Self::Error> {
        Ok(Self {
            id: row.id,
            isbn: u64::try_from(row.isbn).map_err(|e| {
                LibraryError::StorageFailed(sqlx::Error::ColumnDecode {
                    index: "isbn".into(),
                    source: e.into(),
                })
            })?,
            title: row.title,
            author: row.author,
            language: row.language,
            page_count: u32::try_from(row.page_count).map_err(|e| {
                LibraryError::StorageFailed(sqlx::Error::ColumnDecode {
                    index: "page_count".into(),
                    source: e.into(),
                })
            })?,
            publisher: row.publisher,
            genre: row.genre.parse::<Genre>().map_err(|e| {
                LibraryError::StorageFailed(sqlx::Error::ColumnDecode {
                    index: "genre".into(),
                    source: e.into(),
                })
            })?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, FromRow)]
struct LoanRow {
    id: i64,
    book_id: i64,
    member_id: i64,
    lent_date: jiff_sqlx::Date,
    /// `None` means the book is still out.
    returned_on: Option<jiff_sqlx::Date>,
}

impl From<LoanRow> for Loan {
    fn from(row: LoanRow) -> Self {
        Self {
            id: row.id,
            book_id: row.book_id,
            member_id: row.member_id,
            lent_date: row.lent_date.to_jiff(),
            returned_on: row.returned_on.map(|d| d.to_jiff()),
        }
    }
}

/// Locks the live member row until the caller's transaction ends.
async fn lock_live_member(conn: &mut PgConnection, id: i64) -> Result<(), LibraryError> {
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM members
         WHERE id = $1 AND archived_at IS NULL
         FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or(LibraryError::MemberNotFound(id))
}

/// Locks the live book row until the caller's transaction ends.
async fn lock_live_book(conn: &mut PgConnection, id: i64) -> Result<(), LibraryError> {
    sqlx::query_scalar::<_, i64>(
        "SELECT id FROM books
         WHERE id = $1 AND archived_at IS NULL
         FOR UPDATE",
    )
    .bind(id)
    .fetch_optional(conn)
    .await?
    .map(|_| ())
    .ok_or(LibraryError::BookNotFound(id))
}

/// Call only after locking the book row.
async fn book_is_out(conn: &mut PgConnection, book_id: i64) -> Result<bool, LibraryError> {
    let out = sqlx::query_scalar(
        "SELECT EXISTS (
             SELECT 1 FROM loans
             WHERE book_id = $1 AND returned_on IS NULL
         )",
    )
    .bind(book_id)
    .fetch_one(conn)
    .await?;

    Ok(out)
}

/// Call only after locking the member row.
async fn open_loan_count(conn: &mut PgConnection, member_id: i64) -> Result<i64, LibraryError> {
    let count = sqlx::query_scalar(
        "SELECT COUNT(*) FROM loans
         WHERE member_id = $1 AND returned_on IS NULL",
    )
    .bind(member_id)
    .fetch_one(conn)
    .await?;

    Ok(count)
}

#[async_trait]
impl LibraryStore for PgStore {
    async fn add_book(&self, draft: BookDraft) -> Result<i64, LibraryError> {
        draft.validate()?;

        let id: i64 = sqlx::query_scalar(
            "INSERT INTO books (isbn, title, author, language, page_count, publisher, genre)
            VALUES ($1, $2, $3, $4, $5, $6, $7)
            RETURNING id",
        )
        .bind(draft.isbn as i64)
        .bind(draft.title)
        .bind(draft.author)
        .bind(draft.language)
        .bind(draft.page_count as i64)
        .bind(draft.publisher)
        .bind(String::from(draft.genre))
        .fetch_one(&self.pool)
        .await?;

        Ok(id)
    }

    async fn get_book(&self, id: i64) -> Result<Option<Book>, LibraryError> {
        let row = sqlx::query_as::<_, BookRow>(
            "SELECT * FROM books WHERE id = $1 AND archived_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(book) => Ok(Some(Book::try_from(book)?)),
            None => Ok(None),
        }
    }

    async fn get_all_books(&self) -> Result<Vec<Book>, LibraryError> {
        let rows = sqlx::query_as::<_, BookRow>(
            "SELECT *
            FROM books
            WHERE archived_at IS NULL
            ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;

        let books = rows
            .into_iter()
            .map(Book::try_from)
            .collect::<Result<Vec<_>, _>>()?;

        Ok(books)
    }

    async fn update_book(&self, id: i64, patch: BookPatch) -> Result<Book, LibraryError> {
        patch.validate()?;

        let row = sqlx::query_as::<_, BookRow>(
            "UPDATE books
            SET title      = COALESCE($1, title),
                author     = COALESCE($2, author),
                language   = COALESCE($3, language),
                page_count = COALESCE($4, page_count),
                publisher  = COALESCE($5, publisher),
                genre      = COALESCE($6, genre)
            WHERE id = $7
                AND archived_at IS NULL
            RETURNING *",
        )
        .bind(patch.title)
        .bind(patch.author)
        .bind(patch.language)
        .bind(patch.page_count.map(|v| v as i64))
        .bind(patch.publisher)
        .bind(patch.genre.map(String::from))
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(book) => Ok(Book::try_from(book)?),
            None => Err(LibraryError::BookNotFound(id)),
        }
    }

    async fn delete_book(&self, id: i64) -> Result<Book, LibraryError> {
        let mut tx = self.pool.begin().await?;

        lock_live_book(&mut tx, id).await?;

        if book_is_out(&mut tx, id).await? {
            return Err(LibraryError::BookAlreadyLoaned(id));
        }

        let row = sqlx::query_as::<_, BookRow>(
            "UPDATE books
             SET archived_at = CURRENT_TIMESTAMP
             WHERE id = $1
             RETURNING *",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;

        let book = Book::try_from(row)?;
        tx.commit().await?;

        Ok(book)
    }

    async fn loan(
        &self,
        book_id: i64,
        member_id: i64,
        now_date: Date,
    ) -> Result<Loan, LibraryError> {
        let mut tx = self.pool.begin().await?;

        lock_live_member(&mut tx, member_id).await?;
        lock_live_book(&mut tx, book_id).await?;

        if book_is_out(&mut tx, book_id).await? {
            return Err(LibraryError::BookAlreadyLoaned(book_id));
        }

        if open_loan_count(&mut tx, member_id).await? >= MAX_LOANS_PER_MEMBER as i64 {
            return Err(LibraryError::LoanLimitReached(member_id));
        }

        let row = sqlx::query_as::<_, LoanRow>(
            "INSERT INTO loans (book_id, member_id, lent_date)
             VALUES ($1, $2, $3)
             RETURNING *",
        )
        .bind(book_id)
        .bind(member_id)
        .bind(now_date.to_sqlx())
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(row.into())
    }

    async fn return_loan(&self, loan_id: i64, now_date: Date) -> Result<Loan, LibraryError> {
        let returned = sqlx::query_as::<_, LoanRow>(
            "UPDATE loans
             SET returned_on = $2
             WHERE id = $1 AND returned_on IS NULL
             RETURNING *",
        )
        .bind(loan_id)
        .bind(now_date.to_sqlx())
        .fetch_optional(&self.pool)
        .await?;

        if let Some(row) = returned {
            return Ok(row.into());
        }

        let exists: bool = sqlx::query_scalar("SELECT EXISTS (SELECT 1 FROM loans WHERE id = $1)")
            .bind(loan_id)
            .fetch_one(&self.pool)
            .await?;

        if exists {
            Err(LibraryError::LoanAlreadyReturned(loan_id))
        } else {
            Err(LibraryError::LoanNotFound(loan_id))
        }
    }

    async fn loans_of(&self, member_id: i64) -> Result<Vec<Book>, LibraryError> {
        if self.get_member(member_id).await?.is_none() {
            return Err(LibraryError::MemberNotFound(member_id));
        }

        let rows = sqlx::query_as::<_, BookRow>(
            "SELECT books.*
             FROM loans
             JOIN books ON books.id = loans.book_id
             WHERE loans.member_id = $1
               AND loans.returned_on IS NULL
             ORDER BY loans.id",
        )
        .bind(member_id)
        .fetch_all(&self.pool)
        .await?;

        rows.into_iter().map(Book::try_from).collect()
    }

    async fn add_member(&self, draft: MemberDraft) -> Result<i64, LibraryError> {
        draft.validate()?;
        let email = draft.email.trim();

        let id = sqlx::query_scalar(
            "INSERT INTO members (email, name)
            VALUES ($1, $2)
            RETURNING id",
        )
        .bind(email)
        .bind(draft.name)
        .fetch_one(&self.pool)
        .await
        .map_err(|e| match e.as_database_error() {
            Some(db) if db.is_unique_violation() => {
                LibraryError::EmailAlreadyUsed(email.to_string())
            }
            _ => LibraryError::StorageFailed(e),
        })?;

        Ok(id)
    }

    async fn get_member(&self, id: i64) -> Result<Option<Member>, LibraryError> {
        let row = sqlx::query_as::<_, Member>(
            "SELECT * FROM members WHERE id = $1 AND archived_at IS NULL",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        match row {
            Some(member) => Ok(Some(member)),
            None => Ok(None),
        }
    }

    async fn delete_member(&self, id: i64) -> Result<Member, LibraryError> {
        let mut tx = self.pool.begin().await?;

        lock_live_member(&mut tx, id).await?;

        if open_loan_count(&mut tx, id).await? > 0 {
            return Err(LibraryError::MemberHasLoans(id));
        }

        let member = sqlx::query_as::<_, Member>(
            "UPDATE members
             SET archived_at = CURRENT_TIMESTAMP
             WHERE id = $1
             RETURNING *",
        )
        .bind(id)
        .fetch_one(&mut *tx)
        .await?;

        tx.commit().await?;

        Ok(member)
    }

    async fn get_all_members(&self) -> Result<Vec<Member>, LibraryError> {
        let members = sqlx::query_as::<_, Member>(
            "SELECT *
            FROM members
            WHERE archived_at IS NULL
            ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(members)
    }

    async fn overdue_loans(&self, today: Date) -> Result<Vec<Loan>, LibraryError> {
        let rows = sqlx::query_as::<_, LoanRow>(
            "SELECT * FROM loans WHERE returned_on IS NULL ORDER BY id",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(rows
            .into_iter()
            .map(Loan::from)
            .filter(|loan| loan.is_overdue(today))
            .collect())
    }

    async fn get_available_book_ids(&self) -> Result<Vec<i64>, LibraryError> {
        let ids = sqlx::query_scalar::<_, i64>(
            "SELECT id
            FROM books
            WHERE archived_at IS NULL
              AND id NOT IN (SELECT book_id FROM loans WHERE returned_on IS NULL)",
        )
        .fetch_all(&self.pool)
        .await?;

        Ok(ids)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::date;
    use sqlx::postgres::PgConnectOptions;
    use std::sync::Arc;

    type TestResult = Result<(), LibraryError>;

    const DAY: Date = date(2026, 1, 10);

    const ISBN_A: u64 = 9780306406157;
    const ISBN_B: u64 = 9780134685991;
    const ISBN_C: u64 = 9781593278281;

    const MISSING_ID: i64 = 999_999;

    /// A distinct ISBN-13 with a valid check digit for each `n`.
    fn isbn(n: u64) -> u64 {
        let body = 978_000_000_000 + n;
        let sum: u64 = (0..12u32)
            .map(|i| {
                let digit = body / 10u64.pow(i) % 10;
                if i % 2 == 0 { digit * 3 } else { digit }
            })
            .sum();
        body * 10 + (10 - sum % 10) % 10
    }

    fn draft(isbn: u64, title: &str) -> BookDraft {
        BookDraft {
            isbn,
            title: title.to_string(),
            author: "Test Author".to_string(),
            language: "English".to_string(),
            page_count: 320,
            publisher: "Test Publisher".to_string(),
            genre: Genre::Fantasy,
        }
    }

    fn member_draft(name: &str, email: &str) -> MemberDraft {
        MemberDraft {
            name: name.to_string(),
            email: email.to_string(),
        }
    }

    fn title_patch(title: &str) -> BookPatch {
        BookPatch {
            title: Some(title.to_string()),
            author: None,
            language: None,
            page_count: None,
            publisher: None,
            genre: None,
        }
    }

    async fn book_and_member(store: &PgStore) -> Result<(i64, i64), LibraryError> {
        let book_id = store.add_book(draft(ISBN_A, "Dune")).await?;
        let member_id = store.add_member(member_draft("Ana", "ana@x.com")).await?;
        Ok((book_id, member_id))
    }

    /// Plain SQL, because the loan methods don't exist yet.
    /// Returns the id of the member who holds the loan.
    async fn insert_open_loan(pool: &PgPool, book_id: i64) -> Result<i64, LibraryError> {
        let member_id: i64 = sqlx::query_scalar(
            "INSERT INTO members (name, email)
             VALUES ('Ada', 'ada@example.com')
             RETURNING id",
        )
        .fetch_one(pool)
        .await?;

        sqlx::query(
            "INSERT INTO loans (book_id, member_id, lent_date)
             VALUES ($1, $2, CURRENT_DATE)",
        )
        .bind(book_id)
        .bind(member_id)
        .execute(pool)
        .await?;

        Ok(member_id)
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn add_then_get_returns_the_book(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let expected = draft(ISBN_A, "Dune");

        let id = store.add_book(draft(ISBN_A, "Dune")).await?;
        let book = store.get_book(id).await?.expect("book should exist");

        assert_eq!(book.id, id);
        assert_eq!(book.isbn, expected.isbn);
        assert_eq!(book.title, expected.title);
        assert_eq!(book.author, expected.author);
        assert_eq!(book.language, expected.language);
        assert_eq!(book.page_count, expected.page_count);
        assert_eq!(book.publisher, expected.publisher);
        assert_eq!(book.genre, expected.genre);
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn list_is_in_id_order(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let a = store.add_book(draft(ISBN_A, "A")).await?;
        let b = store.add_book(draft(ISBN_B, "B")).await?;
        let c = store.add_book(draft(ISBN_C, "C")).await?;

        store.update_book(a, title_patch("A2")).await?;

        let ids: Vec<i64> = store.get_all_books().await?.iter().map(|b| b.id).collect();

        assert_eq!(ids, vec![a, b, c]);
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn patch_changes_only_the_given_field(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let id = store.add_book(draft(ISBN_A, "Old title")).await?;
        let before = store.get_book(id).await?.expect("book should exist");

        store.update_book(id, title_patch("New title")).await?;

        let after = store.get_book(id).await?.expect("book should exist");
        let expected = Book {
            title: "New title".to_string(),
            ..before
        };
        assert_eq!(after, expected);
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn missing_book_cannot_be_patched_or_deleted(pool: PgPool) -> TestResult {
        let store = PgStore { pool };

        let patched = store.update_book(MISSING_ID, title_patch("New")).await;
        let deleted = store.delete_book(MISSING_ID).await;

        assert!(matches!(
            patched,
            Err(LibraryError::BookNotFound(MISSING_ID))
        ));
        assert!(matches!(
            deleted,
            Err(LibraryError::BookNotFound(MISSING_ID))
        ));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn deleted_book_is_hidden(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let id = store.add_book(draft(ISBN_A, "Dune")).await?;

        let deleted = store.delete_book(id).await?;

        assert_eq!(deleted.id, id);
        assert!(store.get_book(id).await?.is_none());
        assert!(store.get_all_books().await?.is_empty());
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn archived_book_cannot_be_patched_or_deleted(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let id = store.add_book(draft(ISBN_A, "Dune")).await?;
        store.delete_book(id).await?;

        let patched = store.update_book(id, title_patch("New")).await;
        let deleted = store.delete_book(id).await;

        assert!(matches!(patched, Err(LibraryError::BookNotFound(e)) if e == id));
        assert!(matches!(deleted, Err(LibraryError::BookNotFound(e)) if e == id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn book_on_loan_cannot_be_deleted(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let id = store.add_book(draft(ISBN_A, "Dune")).await?;
        insert_open_loan(&store.pool, id).await?;

        let deleted = store.delete_book(id).await;

        assert!(matches!(deleted, Err(LibraryError::BookAlreadyLoaned(e)) if e == id));
        assert!(store.get_book(id).await?.is_some(), "book must stay live");
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn add_then_get_returns_the_member(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let expected = MemberDraft {
            email: "ana@x.com".to_string(),
            name: "ana".to_string(),
        };

        let id = store
            .add_member(MemberDraft {
                email: "ana@x.com".to_string(),
                name: "ana".to_string(),
            })
            .await?;
        let member = store.get_member(id).await?.expect("member should exist");

        assert_eq!(member.id, id);
        assert_eq!(member.name, expected.name);
        assert_eq!(member.email, expected.email);
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn same_email_with_spaces_and_uppercase_is_rejected(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        store.add_member(member_draft("Ana", "ana@x.com")).await?;

        let second = store
            .add_member(member_draft("Ana", "   anA@x.com   "))
            .await;

        assert!(matches!(second, Err(LibraryError::EmailAlreadyUsed(e)) if e == "anA@x.com"));
        assert_eq!(store.get_all_members().await?.len(), 1);
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn archived_member_email_can_be_reused(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let old_id = store.add_member(member_draft("Ana", "ana@x.com")).await?;
        store.delete_member(old_id).await?;

        let new_id = store.add_member(member_draft("Ana", "ana@x.com")).await?;

        assert_ne!(new_id, old_id);
        assert!(store.get_member(old_id).await?.is_none());
        let member = store
            .get_member(new_id)
            .await?
            .expect("member should exist");
        assert_eq!(member.email, "ana@x.com");
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn deleting_member_with_open_loan_is_rejected(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let book_id = store.add_book(draft(ISBN_A, "Dune")).await?;
        let member_id = insert_open_loan(&store.pool, book_id).await?;

        let deleted = store.delete_member(member_id).await;

        assert!(matches!(deleted, Err(LibraryError::MemberHasLoans(e)) if e == member_id));
        assert!(
            store.get_member(member_id).await?.is_some(),
            "member must stay live"
        );
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn loan_then_return_round_trip(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, member_id) = book_and_member(&store).await?;

        let loan = store.loan(book_id, member_id, DAY).await?;
        assert_eq!(loan.book_id, book_id);
        assert_eq!(loan.member_id, member_id);
        assert_eq!(loan.lent_date, DAY);
        assert_eq!(loan.returned_on, None);

        let held = store.loans_of(member_id).await?;
        assert_eq!(held.len(), 1);
        assert_eq!(held[0].id, book_id);
        assert!(store.get_available_book_ids().await?.is_empty());

        let back_on = date(2026, 1, 15);
        let returned = store.return_loan(loan.id, back_on).await?;
        assert_eq!(returned.id, loan.id);
        assert_eq!(returned.returned_on, Some(back_on));

        assert!(store.loans_of(member_id).await?.is_empty());
        assert_eq!(store.get_available_book_ids().await?, vec![book_id]);

        store.loan(book_id, member_id, back_on).await?;
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn loan_rejects_missing_or_archived_member(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, member_id) = book_and_member(&store).await?;
        store.delete_member(member_id).await?;

        let missing = store.loan(book_id, MISSING_ID, DAY).await;
        let archived = store.loan(book_id, member_id, DAY).await;

        assert!(matches!(
            missing,
            Err(LibraryError::MemberNotFound(MISSING_ID))
        ));
        assert!(matches!(archived, Err(LibraryError::MemberNotFound(e)) if e == member_id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn loan_rejects_missing_or_archived_book(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, member_id) = book_and_member(&store).await?;
        store.delete_book(book_id).await?;

        let missing = store.loan(MISSING_ID, member_id, DAY).await;
        let archived = store.loan(book_id, member_id, DAY).await;

        assert!(matches!(
            missing,
            Err(LibraryError::BookNotFound(MISSING_ID))
        ));
        assert!(matches!(archived, Err(LibraryError::BookNotFound(e)) if e == book_id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn book_already_out_cannot_be_loaned(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, ana) = book_and_member(&store).await?;
        let bob = store.add_member(member_draft("Bob", "bob@x.com")).await?;
        store.loan(book_id, ana, DAY).await?;

        let second = store.loan(book_id, bob, DAY).await;

        assert!(matches!(second, Err(LibraryError::BookAlreadyLoaned(e)) if e == book_id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn loan_limit_is_enforced(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let member_id = store.add_member(member_draft("Ana", "ana@x.com")).await?;
        let max = MAX_LOANS_PER_MEMBER as u64;

        for n in 0..max {
            let book_id = store.add_book(draft(isbn(n), "Book")).await?;
            store.loan(book_id, member_id, DAY).await?;
        }
        let extra = store.add_book(draft(isbn(max), "Extra")).await?;

        let refused = store.loan(extra, member_id, DAY).await;

        assert!(matches!(refused, Err(LibraryError::LoanLimitReached(_))));
        assert_eq!(store.loans_of(member_id).await?.len() as u64, max);
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn simultaneous_loans_of_one_book_succeed_once(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, ana) = book_and_member(&store).await?;
        let bob = store.add_member(member_draft("Bob", "bob@x.com")).await?;

        let (a, b) = tokio::join!(store.loan(book_id, ana, DAY), store.loan(book_id, bob, DAY),);

        assert_ne!(a.is_ok(), b.is_ok(), "exactly one loan must succeed");
        let loser = if a.is_err() { a } else { b };
        assert!(matches!(loser, Err(LibraryError::BookAlreadyLoaned(e)) if e == book_id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn missing_and_returned_loans_give_different_errors(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, member_id) = book_and_member(&store).await?;
        let loan = store.loan(book_id, member_id, DAY).await?;
        store.return_loan(loan.id, DAY).await?;

        let missing = store.return_loan(MISSING_ID, DAY).await;
        let again = store.return_loan(loan.id, DAY).await;

        assert!(matches!(
            missing,
            Err(LibraryError::LoanNotFound(MISSING_ID))
        ));
        assert!(matches!(again, Err(LibraryError::LoanAlreadyReturned(e)) if e == loan.id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn simultaneous_returns_succeed_once(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let (book_id, member_id) = book_and_member(&store).await?;
        let loan = store.loan(book_id, member_id, DAY).await?;

        let (a, b) = tokio::join!(
            store.return_loan(loan.id, DAY),
            store.return_loan(loan.id, DAY),
        );

        assert_ne!(a.is_ok(), b.is_ok(), "exactly one return must succeed");
        let loser = if a.is_err() { a } else { b };
        assert!(matches!(loser, Err(LibraryError::LoanAlreadyReturned(e)) if e == loan.id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn loans_of_rejects_missing_or_archived_member(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let id = store.add_member(member_draft("Ana", "ana@x.com")).await?;
        store.delete_member(id).await?;

        let missing = store.loans_of(MISSING_ID).await;
        let archived = store.loans_of(id).await;

        assert!(matches!(
            missing,
            Err(LibraryError::MemberNotFound(MISSING_ID))
        ));
        assert!(matches!(archived, Err(LibraryError::MemberNotFound(e)) if e == id));
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn overdue_lists_only_old_open_loans(pool: PgPool) -> TestResult {
        let store = PgStore { pool };
        let member_id = store.add_member(member_draft("Ana", "ana@x.com")).await?;
        let a = store.add_book(draft(ISBN_A, "A")).await?;
        let b = store.add_book(draft(ISBN_B, "B")).await?;
        let c = store.add_book(draft(ISBN_C, "C")).await?;
        let long_ago = date(2020, 1, 1);

        // Return the first one straight away to stay clear of the loan limit.
        let returned = store.loan(a, member_id, long_ago).await?;
        store.return_loan(returned.id, DAY).await?;
        let old = store.loan(b, member_id, long_ago).await?;
        store.loan(c, member_id, DAY).await?;

        let ids: Vec<i64> = store
            .overdue_loans(DAY)
            .await?
            .iter()
            .map(|l| l.id)
            .collect();

        assert_eq!(ids, vec![old.id]);
        Ok(())
    }

    /// Two stores with their own pools stand in for two copies of the API.
    async fn two_stores(
        pool_opts: PgPoolOptions,
        connect_opts: PgConnectOptions,
    ) -> Result<[Arc<PgStore>; 2], LibraryError> {
        let pool_a = pool_opts.clone().connect_with(connect_opts.clone()).await?;
        let pool_b = pool_opts.connect_with(connect_opts).await?;

        // Open every connection now. Opening one takes longer than a loan, so
        // otherwise the requests would run almost one by one and never race.
        for pool in [&pool_a, &pool_b] {
            let mut open = Vec::new();
            for _ in 0..pool.options().get_max_connections() {
                open.push(pool.acquire().await?);
            }
        }

        Ok([
            Arc::new(PgStore { pool: pool_a }),
            Arc::new(PgStore { pool: pool_b }),
        ])
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn fifty_members_racing_through_two_stores_get_one_loan(
        pool_opts: PgPoolOptions,
        connect_opts: PgConnectOptions,
    ) -> TestResult {
        const MEMBERS: usize = 50;

        let stores = two_stores(pool_opts, connect_opts).await?;

        let book_id = stores[0].add_book(draft(ISBN_A, "Dune")).await?;
        let mut member_ids = Vec::with_capacity(MEMBERS);
        for i in 0..MEMBERS {
            let member = member_draft(&format!("Member {i}"), &format!("member{i}@x.com"));
            member_ids.push(stores[0].add_member(member).await?);
        }

        let mut handles = Vec::with_capacity(MEMBERS);
        for (i, member_id) in member_ids.into_iter().enumerate() {
            let store = Arc::clone(&stores[i % stores.len()]);
            handles.push(tokio::spawn(async move {
                store.loan(book_id, member_id, DAY).await
            }));
        }

        let mut loaned = 0;
        let mut refused = 0;
        for handle in handles {
            match handle.await.expect("task panicked") {
                Ok(_) => loaned += 1,
                Err(LibraryError::BookAlreadyLoaned(id)) if id == book_id => refused += 1,
                Err(other) => panic!("unexpected error: {other:?}"),
            }
        }

        assert_eq!(loaned, 1, "exactly one loan must succeed");
        assert_eq!(refused, MEMBERS - 1);

        for store in &stores {
            store.pool.close().await;
        }
        Ok(())
    }

    #[sqlx::test(migrations = "../../migrations")]
    async fn one_member_racing_for_ten_books_stops_at_the_loan_limit(
        pool_opts: PgPoolOptions,
        connect_opts: PgConnectOptions,
    ) -> TestResult {
        const BOOKS: usize = 10;

        let stores = two_stores(pool_opts, connect_opts).await?;

        let member_id = stores[0]
            .add_member(member_draft("Ana", "ana@x.com"))
            .await?;
        let mut book_ids = Vec::with_capacity(BOOKS);
        for n in 0..BOOKS {
            book_ids.push(stores[0].add_book(draft(isbn(n as u64), "Book")).await?);
        }

        let mut handles = Vec::with_capacity(BOOKS);
        for (i, book_id) in book_ids.into_iter().enumerate() {
            let store = Arc::clone(&stores[i % stores.len()]);
            handles.push(tokio::spawn(async move {
                store.loan(book_id, member_id, DAY).await
            }));
        }

        let mut loaned = 0;
        let mut refused = 0;
        for handle in handles {
            match handle.await.expect("task panicked") {
                Ok(_) => loaned += 1,
                Err(LibraryError::LoanLimitReached(id)) if id == member_id => refused += 1,
                Err(other) => panic!("unexpected error: {other:?}"),
            }
        }

        assert_eq!(loaned, MAX_LOANS_PER_MEMBER);
        assert_eq!(refused, BOOKS - MAX_LOANS_PER_MEMBER);
        assert_eq!(
            stores[0].loans_of(member_id).await?.len(),
            MAX_LOANS_PER_MEMBER
        );

        for store in &stores {
            store.pool.close().await;
        }
        Ok(())
    }
}
