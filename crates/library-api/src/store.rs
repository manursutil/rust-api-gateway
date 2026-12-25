use std::{collections::BTreeMap, sync::Arc, sync::Mutex};

use async_trait::async_trait;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::loan::Loan;

use super::{
    book::{Book, BookDraft, BookPatch},
    error::LibraryError,
    member::{Member, MemberDraft},
};

/// How many books a member can have on loan at once.
pub const MAX_LOANS_PER_MEMBER: usize = 3;

/// The library's data, also used as its JSON representation.
#[derive(Debug, Serialize, Deserialize)]
struct LibraryState {
    books: BTreeMap<i64, Book>,
    members: BTreeMap<i64, Member>,
    loans: BTreeMap<i64, Loan>,
    next_book_id: i64,
    next_member_id: i64,
    next_loan_id: i64,
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            books: BTreeMap::new(),
            members: BTreeMap::new(),
            loans: BTreeMap::new(),
            next_book_id: 1,
            next_member_id: 1,
            next_loan_id: 1,
        }
    }
}

impl LibraryState {
    /// The open loan for a book, if it is lent out.
    fn current_loan(&self, book_id: i64) -> Option<&Loan> {
        self.loans
            .values()
            .find(|loan| loan.book_id == book_id && loan.is_open())
    }
}

#[async_trait]
pub trait LibraryStore: Send + Sync {
    /// Validates and adds a book, returning its new id.
    async fn add_book(&self, draft: BookDraft) -> Result<i64, LibraryError>;
    /// Returns a copy of the stored book
    async fn get_book(&self, id: i64) -> Result<Option<Book>, LibraryError>;
    /// Returns a vector containing all the books in the library.
    async fn get_all_books(&self) -> Result<Vec<Book>, LibraryError>;
    /// Applies a patch to a book, returning the updated copy.
    async fn update_book(&self, id: i64, patch: BookPatch) -> Result<Book, LibraryError>;
    /// Deletes a book and returns it. Fails if the book is on loan.
    async fn delete_book(&self, id: i64) -> Result<Book, LibraryError>;
    /// Loans a book to a member, returning the new loan.
    /// Fails if the book is on loan or the member has reached the limit.
    async fn loan(
        &self,
        book_id: i64,
        member_id: i64,
        now_date: Date,
    ) -> Result<Loan, LibraryError>;
    /// Closes a loan by its id, returning the closed loan.
    async fn return_loan(&self, loan_id: i64, now_date: Date) -> Result<Loan, LibraryError>;
    /// Returns the books a member has on loan.
    async fn loans_of(&self, member_id: i64) -> Result<Vec<Book>, LibraryError>;
    /// Validates and adds a member, returning their new id.
    /// Fails if another member already uses the email.
    async fn add_member(&self, draft: MemberDraft) -> Result<i64, LibraryError>;
    /// Returns a copy of the stored member.
    async fn get_member(&self, id: i64) -> Result<Option<Member>, LibraryError>;
    /// Deletes a member and returns them. Fails if they still have loans.
    async fn delete_member(&self, id: i64) -> Result<Member, LibraryError>;
    /// Returns a vector containing all the members of the library.
    async fn get_all_members(&self) -> Result<Vec<Member>, LibraryError>;
    async fn overdue_loans(&self, today: Date) -> Result<Vec<Loan>, LibraryError>;
    async fn get_available_book_ids(&self) -> Result<Vec<i64>, LibraryError>;
}

pub type SharedStore = Arc<dyn LibraryStore>;

#[async_trait]
impl LibraryStore for Library {
    async fn get_book(&self, id: i64) -> Result<Option<Book>, LibraryError> {
        Ok(self.state.lock().unwrap().books.get(&id).cloned())
    }

    async fn add_book(&self, draft: BookDraft) -> Result<i64, LibraryError> {
        draft.validate()?;

        let mut state = self.state.lock().unwrap();
        let id = state.next_book_id;
        state.next_book_id += 1;
        state.books.insert(id, draft.into_book(id));

        Ok(id)
    }

    async fn get_all_books(&self) -> Result<Vec<Book>, LibraryError> {
        Ok(self.state.lock().unwrap().books.values().cloned().collect())
    }

    async fn update_book(&self, id: i64, patch: BookPatch) -> Result<Book, LibraryError> {
        patch.validate()?;

        let mut state = self.state.lock().unwrap();
        let book = state
            .books
            .get_mut(&id)
            .ok_or(LibraryError::BookNotFound(id))?;

        patch.apply_to(book);

        Ok(book.clone())
    }

    async fn delete_book(&self, id: i64) -> Result<Book, LibraryError> {
        let mut state = self.state.lock().unwrap();

        if state.current_loan(id).is_some() {
            return Err(LibraryError::BookAlreadyLoaned(id));
        }

        state
            .books
            .remove(&id)
            .ok_or(LibraryError::BookNotFound(id))
    }

    async fn loan(
        &self,
        book_id: i64,
        member_id: i64,
        now_date: Date,
    ) -> Result<Loan, LibraryError> {
        let mut state = self.state.lock().unwrap();

        if !state.members.contains_key(&member_id) {
            return Err(LibraryError::MemberNotFound(member_id));
        }
        if !state.books.contains_key(&book_id) {
            return Err(LibraryError::BookNotFound(book_id));
        }
        if state.current_loan(book_id).is_some() {
            return Err(LibraryError::BookAlreadyLoaned(book_id));
        }

        let open_loans = state
            .loans
            .values()
            .filter(|loan| loan.member_id == member_id && loan.is_open())
            .count();
        if open_loans >= MAX_LOANS_PER_MEMBER {
            return Err(LibraryError::LoanLimitReached(member_id));
        }

        let id = state.next_loan_id;
        state.next_loan_id += 1;

        let loan = Loan {
            id,
            book_id,
            member_id,
            lent_date: now_date,
            returned_on: None,
        };
        state.loans.insert(id, loan.clone());

        Ok(loan)
    }

    async fn return_loan(&self, loan_id: i64, now_date: Date) -> Result<Loan, LibraryError> {
        let mut state = self.state.lock().unwrap();

        let loan = state
            .loans
            .get_mut(&loan_id)
            .ok_or(LibraryError::LoanNotFound(loan_id))?;

        if !loan.is_open() {
            return Err(LibraryError::LoanAlreadyReturned(loan_id));
        }

        loan.returned_on = Some(now_date);
        Ok(loan.clone())
    }

    async fn loans_of(&self, member_id: i64) -> Result<Vec<Book>, LibraryError> {
        let state = self.state.lock().unwrap();

        if !state.members.contains_key(&member_id) {
            return Err(LibraryError::MemberNotFound(member_id));
        }

        Ok(state
            .loans
            .values()
            .filter(|loan| loan.member_id == member_id && loan.is_open())
            .filter_map(|loan| state.books.get(&loan.book_id))
            .cloned()
            .collect())
    }

    async fn add_member(&self, draft: MemberDraft) -> Result<i64, LibraryError> {
        draft.validate()?;

        let mut state = self.state.lock().unwrap();

        let email = draft.email.trim();
        if state
            .members
            .values()
            .any(|member| member.email.eq_ignore_ascii_case(email))
        {
            return Err(LibraryError::EmailAlreadyUsed(email.to_string()));
        }

        let id = state.next_member_id;
        state.next_member_id += 1;
        state.members.insert(id, draft.into_member(id));

        Ok(id)
    }

    async fn get_member(&self, id: i64) -> Result<Option<Member>, LibraryError> {
        Ok(self.state.lock().unwrap().members.get(&id).cloned())
    }

    async fn delete_member(&self, id: i64) -> Result<Member, LibraryError> {
        let mut state = self.state.lock().unwrap();

        if state
            .loans
            .values()
            .any(|loan| loan.member_id == id && loan.is_open())
        {
            return Err(LibraryError::MemberHasLoans(id));
        }

        state
            .members
            .remove(&id)
            .ok_or(LibraryError::MemberNotFound(id))
    }

    async fn get_all_members(&self) -> Result<Vec<Member>, LibraryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .members
            .values()
            .cloned()
            .collect())
    }

    async fn overdue_loans(&self, today: Date) -> Result<Vec<Loan>, LibraryError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .loans
            .values()
            .filter(|loan| loan.is_overdue(today))
            .cloned()
            .collect())
    }

    async fn get_available_book_ids(&self) -> Result<Vec<i64>, LibraryError> {
        let state = self.state.lock().unwrap();

        let ids = state
            .books
            .keys()
            .copied()
            .filter(|&id| state.current_loan(id).is_none())
            .collect();

        Ok(ids)
    }
}

#[derive(Debug, Default)]
pub struct Library {
    state: Mutex<LibraryState>,
}

impl Library {
    /// Creates a new default library
    pub fn new() -> Self {
        Self::default()
    }

    pub async fn is_book_available(&self, id: i64) -> Result<bool, LibraryError> {
        let state = self.state.lock().unwrap();
        Ok(state.books.contains_key(&id) && state.current_loan(id).is_none())
    }
}

#[cfg(test)]
mod tests {
    use super::super::{genre::Genre, test_support::book_draft};
    use super::*;

    /// Library with three books, with ids 1, 2 and 3.
    async fn init_library() -> Library {
        let library = Library::new();

        let drafts = [
            book_draft(),
            BookDraft {
                isbn: 9_780_547_928_227,
                title: "The Hobbit".to_string(),
                author: "J.R.R. Tolkien".to_string(),
                page_count: 300,
                publisher: "Mariner Books".to_string(),
                genre: Genre::Fantasy,
                ..book_draft()
            },
            BookDraft {
                isbn: 9_780_141_439_518,
                title: "Pride and Prejudice".to_string(),
                author: "Jane Austen".to_string(),
                page_count: 480,
                publisher: "Penguin Classics".to_string(),
                genre: Genre::Romance,
                ..book_draft()
            },
        ];

        for draft in drafts {
            library
                .add_book(draft)
                .await
                .expect("valid book should be added");
        }

        library
    }

    /// Get the ids of a slice of books
    fn map_ids(books: &[Book]) -> Vec<i64> {
        books.iter().map(|b| b.id).collect()
    }

    /// Tries to add a member. Returns the `Result` so error cases can use it too.
    async fn add_member(library: &Library, name: &str, email: &str) -> Result<i64, LibraryError> {
        library
            .add_member(MemberDraft {
                email: email.to_string(),
                name: name.to_string(),
            })
            .await
    }

    /// The three-book library plus one member. Returns the member's id too.
    async fn init_library_with_member() -> (Library, i64) {
        let library = init_library().await;
        let member_id = add_member(&library, "Ana", "ana@example.com")
            .await
            .unwrap();
        (library, member_id)
    }

    // BOOKS

    #[tokio::test]
    async fn adds_a_book() {
        let library = init_library().await;
        let id = library.add_book(book_draft()).await.unwrap();

        assert_eq!(id, 4);
        assert_eq!(library.get_all_books().await.unwrap().len(), 4);
    }

    #[tokio::test]
    async fn add_book_rejects_invalid_draft() {
        let library = Library::new();
        let draft = BookDraft {
            page_count: 0,
            ..book_draft()
        };

        assert!(matches!(
            library.add_book(draft).await,
            Err(LibraryError::InvalidPageCount)
        ));
        assert!(library.get_all_books().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn gets_a_book() {
        let library = init_library().await;
        let book = library.get_book(1).await.unwrap();

        assert_eq!(book, Some(book_draft().into_book(1)));
    }

    #[tokio::test]
    async fn missing_book_is_none() {
        let library = init_library().await;
        assert!(library.get_book(999).await.unwrap().is_none());
    }

    // TODO: Non numeric id

    #[tokio::test]
    async fn lists_all_books() {
        let library = init_library().await;
        assert_eq!(map_ids(&library.get_all_books().await.unwrap()), [1, 2, 3]);
    }

    #[tokio::test]
    async fn updates_fields_and_stores_them() {
        let library = init_library().await;
        let original = library.get_book(1).await.unwrap().unwrap();

        let patch = BookPatch {
            title: Some("Dune Messiah".to_string()),
            page_count: Some(350),
            ..BookPatch::default()
        };
        let updated = library.update_book(1, patch).await.unwrap();

        let expected = Book {
            title: "Dune Messiah".to_string(),
            page_count: 350,
            ..original
        };
        assert_eq!(updated, expected);
        assert_eq!(library.get_book(1).await.unwrap(), Some(expected));
    }

    #[tokio::test]
    async fn empty_patch_changes_nothing() {
        let library = init_library().await;
        let original = library.get_book(1).await.unwrap().unwrap();

        let updated = library.update_book(1, BookPatch::default()).await.unwrap();

        assert_eq!(updated, original);
        assert_eq!(library.get_book(1).await.unwrap(), Some(original));
    }

    #[tokio::test]
    async fn update_book_rejects_invalid_patch() {
        let library = init_library().await;
        let original = library.get_book(1).await.unwrap();
        let patch = BookPatch {
            title: Some(String::new()),
            ..BookPatch::default()
        };

        assert!(matches!(
            library.update_book(1, patch).await,
            Err(LibraryError::EmptyField("title"))
        ));
        assert_eq!(library.get_book(1).await.unwrap(), original);
    }

    #[tokio::test]
    async fn update_book_rejects_missing_book() {
        let library = init_library().await;
        let result = library.update_book(999, BookPatch::default()).await;

        assert!(matches!(result, Err(LibraryError::BookNotFound(999))));
    }

    #[tokio::test]
    async fn deletes_a_book() {
        let library = init_library().await;

        let deleted = library.delete_book(1).await.unwrap();

        assert_eq!(deleted.id, 1);
        assert!(library.get_book(1).await.unwrap().is_none());
        assert_eq!(map_ids(&library.get_all_books().await.unwrap()), [2, 3]);
    }

    #[tokio::test]
    async fn cannot_delete_a_book_twice() {
        let library = init_library().await;
        library.delete_book(1).await.unwrap();

        assert!(matches!(
            library.delete_book(1).await,
            Err(LibraryError::BookNotFound(1))
        ));
    }

    // LOANS

    #[tokio::test]
    async fn loans_a_book() {
        let (library, member_id) = init_library_with_member().await;

        let date: Date = "2027-01-01".parse().unwrap();
        let loan = library.loan(1, member_id, date).await.unwrap();

        assert_eq!(loan.book_id, 1);
        assert_eq!(loan.member_id, member_id);
        assert!(loan.is_open());
        assert_eq!(map_ids(&library.loans_of(member_id).await.unwrap()), [1]);
    }

    #[tokio::test]
    async fn cannot_loan_a_book_twice() {
        let (library, member_id) = init_library_with_member().await;
        let date: Date = "2027-01-01".parse().unwrap();
        library.loan(1, member_id, date).await.unwrap();

        assert!(matches!(
            library.loan(1, member_id, date).await,
            Err(LibraryError::BookAlreadyLoaned(1))
        ));
    }

    #[tokio::test]
    async fn loan_rejects_missing_book_or_member() {
        let (library, member_id) = init_library_with_member().await;
        let date: Date = "2027-01-01".parse().unwrap();

        assert!(matches!(
            library.loan(999, member_id, date).await,
            Err(LibraryError::BookNotFound(999))
        ));
        assert!(matches!(
            library.loan(1, 999, date).await,
            Err(LibraryError::MemberNotFound(999))
        ));
    }

    #[tokio::test]
    async fn returns_a_book() {
        let (library, member_id) = init_library_with_member().await;
        let loan_date: Date = "2027-01-01".parse().unwrap();
        // Book 3 gets loan 1, so mixing up the ids would fail.
        let loan = library.loan(3, member_id, loan_date).await.unwrap();

        let return_date: Date = "2027-01-10".parse().unwrap();
        let returned = library.return_loan(loan.id, return_date).await.unwrap();

        assert_eq!(returned.id, loan.id);
        assert_eq!(returned.book_id, 3);
        assert!(!returned.is_open());
        assert!(library.loans_of(member_id).await.unwrap().is_empty());
        // It can be lent again.
        assert!(library.loan(3, member_id, loan_date).await.is_ok());
    }

    #[tokio::test]
    async fn return_rejects_missing_or_closed_loan() {
        let (library, member_id) = init_library_with_member().await;
        let return_date: Date = "2027-01-10".parse().unwrap();
        let loan_date: Date = "2027-01-01".parse().unwrap();

        assert!(matches!(
            library.return_loan(999, return_date).await,
            Err(LibraryError::LoanNotFound(999))
        ));

        let loan = library.loan(1, member_id, loan_date).await.unwrap();
        library.return_loan(loan.id, return_date).await.unwrap();
        assert!(matches!(
            library.return_loan(loan.id, return_date).await,
            Err(LibraryError::LoanAlreadyReturned(id)) if id == loan.id
        ));
    }

    #[tokio::test]
    async fn lists_only_the_loans_of_a_member() {
        let (library, ana) = init_library_with_member().await;
        let luis = add_member(&library, "Luis", "luis@example.com")
            .await
            .unwrap();
        let loan_date: Date = "2027-01-01".parse().unwrap();
        library.loan(1, ana, loan_date).await.unwrap();
        library.loan(2, luis, loan_date).await.unwrap();
        library.loan(3, ana, loan_date).await.unwrap();

        assert_eq!(map_ids(&library.loans_of(ana).await.unwrap()), [1, 3]);
        assert_eq!(map_ids(&library.loans_of(luis).await.unwrap()), [2]);
    }

    #[tokio::test]
    async fn loans_of_rejects_missing_member() {
        let library = init_library().await;

        assert!(matches!(
            library.loans_of(999).await,
            Err(LibraryError::MemberNotFound(999))
        ));
    }

    #[tokio::test]
    async fn cannot_delete_a_loaned_book() {
        let (library, member_id) = init_library_with_member().await;
        let loan_date: Date = "2027-01-01".parse().unwrap();
        library.loan(1, member_id, loan_date).await.unwrap();

        assert!(matches!(
            library.delete_book(1).await,
            Err(LibraryError::BookAlreadyLoaned(1))
        ));
        assert!(library.get_book(1).await.unwrap().is_some());
    }

    #[tokio::test]
    async fn cannot_delete_a_member_with_loans() {
        let (library, member_id) = init_library_with_member().await;
        let loan_date: Date = "2027-01-01".parse().unwrap();
        let loan = library.loan(1, member_id, loan_date).await.unwrap();

        assert!(matches!(
            library.delete_member(member_id).await,
            Err(LibraryError::MemberHasLoans(id)) if id == member_id
        ));

        let return_date: Date = "2027-01-10".parse().unwrap();
        library.return_loan(loan.id, return_date).await.unwrap();
        assert!(library.delete_member(member_id).await.is_ok());
    }

    #[tokio::test]
    async fn limits_open_loans_per_member() {
        let (library, member_id) = init_library_with_member().await;
        let fourth = library.add_book(book_draft()).await.unwrap();
        let loan_date: Date = "2027-01-01".parse().unwrap();
        let first = library.loan(1, member_id, loan_date).await.unwrap();
        library.loan(2, member_id, loan_date).await.unwrap();
        library.loan(3, member_id, loan_date).await.unwrap();

        assert!(matches!(
            library.loan(fourth, member_id, loan_date).await,
            Err(LibraryError::LoanLimitReached(id)) if id == member_id
        ));

        let return_date: Date = "2027-01-10".parse().unwrap();
        // Returned loans don't count.
        library.return_loan(first.id, return_date).await.unwrap();
        assert!(library.loan(fourth, member_id, return_date).await.is_ok());
    }

    #[tokio::test]
    async fn tracks_available_books() {
        let (library, member_id) = init_library_with_member().await;
        let loan_date: Date = "2027-01-01".parse().unwrap();
        let loan = library.loan(2, member_id, loan_date).await.unwrap();

        assert_eq!(library.get_available_book_ids().await.unwrap(), [1, 3]);
        assert!(library.is_book_available(1).await.unwrap());
        assert!(!library.is_book_available(2).await.unwrap());
        assert!(!library.is_book_available(999).await.unwrap());

        let return_date: Date = "2027-01-10".parse().unwrap();
        library.return_loan(loan.id, return_date).await.unwrap();
        assert_eq!(library.get_available_book_ids().await.unwrap(), [1, 2, 3]);
    }

    // MEMBERS

    #[tokio::test]
    async fn adds_and_gets_a_member() {
        let library = Library::new();
        let id = add_member(&library, "Ana", "ana@example.com")
            .await
            .unwrap();

        assert_eq!(id, 1);
        assert_eq!(
            library.get_member(id).await.unwrap(),
            Some(Member {
                id,
                email: "ana@example.com".to_string(),
                name: "Ana".to_string()
            })
        );
    }

    #[tokio::test]
    async fn add_member_rejects_invalid_draft() {
        let library = Library::new();

        assert!(matches!(
            add_member(&library, "Ana", "").await,
            Err(LibraryError::EmptyField("email"))
        ));
        assert!(library.get_all_members().await.unwrap().is_empty());
    }

    #[tokio::test]
    async fn missing_member_is_none() {
        let library = Library::new();
        assert!(library.get_member(999).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn rejects_duplicated_email() {
        let library = Library::new();
        add_member(&library, "Ana", "ana@example.com")
            .await
            .unwrap();

        // Case and surrounding spaces are ignored.
        for email in ["ana@example.com", " ANA@example.com "] {
            assert!(matches!(
                add_member(&library, "Other Ana", email).await,
                Err(LibraryError::EmailAlreadyUsed(_))
            ));
        }
    }

    #[tokio::test]
    async fn lists_members() {
        let library = Library::new();
        add_member(&library, "Ana", "ana@example.com")
            .await
            .unwrap();
        add_member(&library, "Luis", "luis@example.com")
            .await
            .unwrap();

        let mut names: Vec<String> = library
            .get_all_members()
            .await
            .unwrap()
            .into_iter()
            .map(|member| member.name)
            .collect();
        names.sort();

        assert_eq!(names, ["Ana", "Luis"]);
    }

    #[tokio::test]
    async fn deletes_a_member() {
        let library = Library::new();
        let id = add_member(&library, "Ana", "ana@example.com")
            .await
            .unwrap();

        assert_eq!(library.delete_member(id).await.unwrap().name, "Ana");
        assert!(library.get_member(id).await.unwrap().is_none());
        assert!(matches!(
            library.delete_member(id).await,
            Err(LibraryError::MemberNotFound(_))
        ));
    }
}
