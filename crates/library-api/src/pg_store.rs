use std::time::Duration;

use async_trait::async_trait;
use jiff::civil::Date;
use sqlx::{FromRow, PgPool, postgres::PgPoolOptions};

use crate::Book;
use crate::BookDraft;
use crate::BookPatch;
use crate::Genre;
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
            genre: Genre::try_from(row.genre.as_str()).map_err(|e| {
                LibraryError::StorageFailed(sqlx::Error::ColumnDecode {
                    index: "genre".into(),
                    source: e.into(),
                })
            })?,
        })
    }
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
        let archived = sqlx::query_as::<_, BookRow>(
            "UPDATE books
             SET archived_at = CURRENT_TIMESTAMP
             WHERE id = $1
               AND archived_at IS NULL
               AND NOT EXISTS (
                   SELECT 1 FROM loans
                   WHERE loans.book_id = books.id
                     AND loans.returned_on IS NULL
               )
             RETURNING *",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(book) = archived {
            return Book::try_from(book);
        }

        let is_live: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                 SELECT 1 FROM books
                 WHERE id = $1 AND archived_at IS NULL
             )",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?;

        if is_live {
            Err(LibraryError::BookAlreadyLoaned(id))
        } else {
            Err(LibraryError::BookNotFound(id))
        }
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
        let archived = sqlx::query_as::<_, Member>(
            "UPDATE members
            SET archived_at = CURRENT_TIMESTAMP
            WHERE id = $1
                AND archived_at IS NULL
                AND NOT EXISTS (
                    SELECT 1 FROM loans
                    WHERE loans.member_id = members.id
                        AND loans.returned_on IS NULL
                )
            RETURNING *",
        )
        .bind(id)
        .fetch_optional(&self.pool)
        .await?;

        if let Some(member) = archived {
            return Ok(member);
        }

        let is_live: bool = sqlx::query_scalar(
            "SELECT EXISTS (
                SELECT 1 FROM members
                WHERE id = $1 AND archived_at IS NULL
            )",
        )
        .bind(id)
        .fetch_one(&self.pool)
        .await?;

        if is_live {
            Err(LibraryError::MemberHasLoans(id))
        } else {
            Err(LibraryError::MemberNotFound(id))
        }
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
        todo!()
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

    type TestResult = Result<(), LibraryError>;

    const ISBN_A: u64 = 9780306406157;
    const ISBN_B: u64 = 9780134685991;
    const ISBN_C: u64 = 9781593278281;

    const MISSING_ID: i64 = 999_999;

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
}
