use std::collections::HashMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use std::sync::Mutex;

#[derive(Debug)]
pub enum LibraryError {
    /// The text is not a known genre.
    InvalidGenre(String),
    /// A required text field is empty. Holds the field name.
    EmptyField(&'static str),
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
    /// The book is not on loan.
    BookNotLoaned(i64),
    /// No member has this id.
    MemberNotFound(i64),
    /// The member still has books on loan.
    MemberHasLoans(i64),
    /// Another member already uses this email.
    EmailAlreadyUsed(String),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGenre(value) => write!(f, "'{value}' is not a valid genre"),
            Self::EmptyField(field) => write!(f, "{field} must not be empty"),
            Self::InvalidPageCount => write!(f, "page count must be greater than zero"),
            Self::TitleTooLong => write!(f, "title must not be longer than 50 bytes"),
            Self::Json(error) => write!(f, "JSON error: {error}"),
            Self::BookNotFound(id) => write!(f, "no book with id {id}"),
            Self::InvalidIsbn(isbn) => write!(f, "{isbn} is not valid"),
            Self::BookAlreadyLoaned(id) => write!(f, "book {id} is already on loan"),
            Self::BookNotLoaned(id) => write!(f, "book {id} is not on loan"),
            Self::MemberNotFound(id) => write!(f, "no member with id {id}"),
            Self::MemberHasLoans(id) => write!(f, "member {id} still has books on loan"),
            Self::EmailAlreadyUsed(email) => write!(f, "email '{email}' is already in use"),
        }
    }
}

impl std::error::Error for LibraryError {}

impl From<serde_json::Error> for LibraryError {
    fn from(error: serde_json::Error) -> Self {
        Self::Json(error)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case", try_from = "String")]
pub enum Genre {
    Fantasy,
    ScienceFiction,
    Mystery,
    Thriller,
    Horror,
    Romance,
    HistoricalFiction,
    Biography,
    History,
    SelfHelp,
    Poetry,
}

impl TryFrom<&str> for Genre {
    type Error = LibraryError;

    fn try_from(value: &str) -> Result<Self, Self::Error> {
        match value.to_lowercase().as_str() {
            "fantasy" => Ok(Self::Fantasy),
            "science-fiction" => Ok(Self::ScienceFiction),
            "mystery" => Ok(Self::Mystery),
            "thriller" => Ok(Self::Thriller),
            "horror" => Ok(Self::Horror),
            "romance" => Ok(Self::Romance),
            "historical-fiction" => Ok(Self::HistoricalFiction),
            "biography" => Ok(Self::Biography),
            "history" => Ok(Self::History),
            "self-help" => Ok(Self::SelfHelp),
            "poetry" => Ok(Self::Poetry),
            _ => Err(LibraryError::InvalidGenre(value.to_string())),
        }
    }
}

impl TryFrom<String> for Genre {
    type Error = LibraryError;

    fn try_from(value: String) -> Result<Self, Self::Error> {
        Self::try_from(value.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Book {
    pub id: i64,
    pub isbn: u64,
    pub title: String,
    pub author: String,
    pub language: String,
    pub page_count: u32,
    pub publisher: String,
    pub genre: Genre,
    /// Id of the member who has the book. `None` means it is available.
    pub loaned_to: Option<i64>,
}

/// A book that has not been assigned an id yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BookDraft {
    pub isbn: u64,
    pub title: String,
    pub author: String,
    pub language: String,
    pub page_count: u32,
    pub publisher: String,
    pub genre: Genre,
}

impl BookDraft {
    fn validate(&self) -> Result<(), LibraryError> {
        let fields = [
            ("title", &self.title),
            ("author", &self.author),
            ("language", &self.language),
        ];
        for (name, value) in fields {
            if value.trim().is_empty() {
                return Err(LibraryError::EmptyField(name));
            }
        }

        if self.page_count == 0 {
            return Err(LibraryError::InvalidPageCount);
        }

        if self.title.len() > 50 {
            return Err(LibraryError::TitleTooLong);
        }

        if !Self::validate_isbn(self.isbn) {
            return Err(LibraryError::InvalidIsbn(self.isbn));
        }

        Ok(())
    }

    /// Checks the length, the 978/979 prefix and the check digit of an ISBN-13.
    fn validate_isbn(isbn: u64) -> bool {
        if !(9_780_000_000_000..=9_799_999_999_999).contains(&isbn) {
            return false;
        }

        let mut remaining = isbn;
        let mut sum = 0;
        for position in 0..13 {
            let digit = remaining % 10;
            sum += if position % 2 == 0 { digit } else { digit * 3 };
            remaining /= 10;
        }

        sum % 10 == 0
    }

    fn into_book(self, id: i64) -> Book {
        Book {
            id,
            isbn: self.isbn,
            title: self.title,
            author: self.author,
            language: self.language,
            page_count: self.page_count,
            publisher: self.publisher,
            genre: self.genre,
            loaned_to: None,
        }
    }
}

/// Fields to change on a book. `None` means "leave as is".
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BookPatch {
    pub title: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub page_count: Option<u32>,
    pub publisher: Option<String>,
    pub genre: Option<Genre>,
}

impl BookPatch {
    fn validate(&self) -> Result<(), LibraryError> {
        let fields = [
            ("title", &self.title),
            ("author", &self.author),
            ("language", &self.language),
        ];
        for (name, value) in fields {
            if value.as_ref().is_some_and(|v| v.trim().is_empty()) {
                return Err(LibraryError::EmptyField(name));
            }
        }

        if self.title.as_ref().is_some_and(|t| t.len() > 50) {
            return Err(LibraryError::TitleTooLong);
        }

        if self.page_count == Some(0) {
            return Err(LibraryError::InvalidPageCount);
        }

        Ok(())
    }

    fn apply_to(self, book: &mut Book) {
        if let Some(title) = self.title {
            book.title = title;
        }
        if let Some(author) = self.author {
            book.author = author;
        }
        if let Some(language) = self.language {
            book.language = language;
        }
        if let Some(page_count) = self.page_count {
            book.page_count = page_count;
        }
        if let Some(publisher) = self.publisher {
            book.publisher = publisher;
        }
        if let Some(genre) = self.genre {
            book.genre = genre;
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Member {
    pub id: i64,
    pub email: String,
    pub name: String,
}

/// A member that has not been assigned an id yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct MemberDraft {
    pub email: String,
    pub name: String,
}

impl MemberDraft {
    fn validate(&self) -> Result<(), LibraryError> {
        for (name, value) in [("email", &self.email), ("name", &self.name)] {
            if value.trim().is_empty() {
                return Err(LibraryError::EmptyField(name));
            }
        }
        Ok(())
    }

    fn into_member(self, id: i64) -> Member {
        Member {
            id,
            email: self.email.trim().to_string(),
            name: self.name,
        }
    }
}

/// The library's data, also used as its JSON representation.
#[derive(Debug, Serialize, Deserialize)]
struct LibraryState {
    books: HashMap<i64, Book>,
    members: HashMap<i64, Member>,
    next_book_id: i64,
    next_member_id: i64,
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            books: HashMap::new(),
            members: HashMap::new(),
            next_book_id: 1,
            next_member_id: 1,
        }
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

    /// Validates and adds a book, returning its new id.
    pub fn add_book(&self, draft: BookDraft) -> Result<i64, LibraryError> {
        draft.validate()?;

        let mut state = self.state.lock().unwrap();
        let id = state.next_book_id;
        state.next_book_id += 1;
        state.books.insert(id, draft.into_book(id));

        Ok(id)
    }

    /// Returns a copy of the stored book
    pub fn get_book(&self, id: i64) -> Option<Book> {
        self.state.lock().unwrap().books.get(&id).cloned()
    }

    /// Returns a vector containing all the books in the library.
    pub fn get_all_books(&self) -> Vec<Book> {
        self.state.lock().unwrap().books.values().cloned().collect()
    }

    /// Applies a patch to a book, returning the updated copy.
    pub fn update_book(&self, id: i64, patch: BookPatch) -> Result<Book, LibraryError> {
        patch.validate()?;

        let mut state = self.state.lock().unwrap();
        let book = state
            .books
            .get_mut(&id)
            .ok_or(LibraryError::BookNotFound(id))?;

        patch.apply_to(book);

        Ok(book.clone())
    }

    /// Deletes a book and returns it. Fails if the book is on loan.
    pub fn delete_book(&self, id: i64) -> Result<Book, LibraryError> {
        let mut state = self.state.lock().unwrap();
        let book = state.books.get(&id).ok_or(LibraryError::BookNotFound(id))?;

        if book.loaned_to.is_some() {
            return Err(LibraryError::BookAlreadyLoaned(id));
        }

        state
            .books
            .remove(&id)
            .ok_or(LibraryError::BookNotFound(id))
    }

    /// Loans a book to a member, returning the updated copy.
    pub fn loan(&self, book_id: i64, member_id: i64) -> Result<Book, LibraryError> {
        let mut state = self.state.lock().unwrap();

        if !state.members.contains_key(&member_id) {
            return Err(LibraryError::MemberNotFound(member_id));
        }

        let book = state
            .books
            .get_mut(&book_id)
            .ok_or(LibraryError::BookNotFound(book_id))?;

        if book.loaned_to.is_some() {
            return Err(LibraryError::BookAlreadyLoaned(book_id));
        }

        book.loaned_to = Some(member_id);
        Ok(book.clone())
    }

    /// Marks a book as returned, returning the updated copy.
    pub fn return_book(&self, book_id: i64) -> Result<Book, LibraryError> {
        let mut state = self.state.lock().unwrap();
        let book = state
            .books
            .get_mut(&book_id)
            .ok_or(LibraryError::BookNotFound(book_id))?;

        if book.loaned_to.take().is_none() {
            return Err(LibraryError::BookNotLoaned(book_id));
        }

        Ok(book.clone())
    }

    /// Returns the books a member has on loan.
    pub fn loans_of(&self, member_id: i64) -> Result<Vec<Book>, LibraryError> {
        let state = self.state.lock().unwrap();

        if !state.members.contains_key(&member_id) {
            return Err(LibraryError::MemberNotFound(member_id));
        }

        Ok(state
            .books
            .values()
            .filter(|book| book.loaned_to == Some(member_id))
            .cloned()
            .collect())
    }

    /// Validates and adds a member, returning their new id.
    /// Fails if another member already uses the email.
    pub fn add_member(&self, draft: MemberDraft) -> Result<i64, LibraryError> {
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

    /// Returns a copy of the stored member.
    pub fn get_member(&self, id: i64) -> Option<Member> {
        self.state.lock().unwrap().members.get(&id).cloned()
    }

    /// Deletes a member and returns them. Fails if they still have loans.
    pub fn delete_member(&self, id: i64) -> Result<Member, LibraryError> {
        let mut state = self.state.lock().unwrap();

        if state.books.values().any(|book| book.loaned_to == Some(id)) {
            return Err(LibraryError::MemberHasLoans(id));
        }

        state
            .members
            .remove(&id)
            .ok_or(LibraryError::MemberNotFound(id))
    }

    /// Returns a vector containing all the members of the library.
    pub fn get_all_members(&self) -> Vec<Member> {
        self.state
            .lock()
            .unwrap()
            .members
            .values()
            .cloned()
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    // BOOKS

    /// A valid draft. Tests can override single fields to make it invalid.
    fn book_draft() -> BookDraft {
        BookDraft {
            isbn: 9_780_441_172_719,
            title: "Dune".to_string(),
            author: "Frank Herbert".to_string(),
            language: "English".to_string(),
            page_count: 612,
            publisher: "Ace".to_string(),
            genre: Genre::ScienceFiction,
        }
    }

    /// The valid draft as JSON, for missing fields and wrong types.
    fn book_json() -> Value {
        serde_json::to_value(book_draft()).unwrap()
    }

    /// Parses JSON that should not be a valid draft and returns the error text.
    fn book_json_error(json: Value) -> String {
        serde_json::from_value::<BookDraft>(json)
            .unwrap_err()
            .to_string()
    }

    /// Library with three books, with ids 1, 2 and 3.
    fn init_library() -> Library {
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
            library.add_book(draft).expect("valid book should be added");
        }

        library
    }

    /// Sorted ids of all books, since `HashMap` order is random.
    fn book_ids(library: &Library) -> Vec<i64> {
        let mut ids: Vec<i64> = library.get_all_books().iter().map(|b| b.id).collect();
        ids.sort();
        ids
    }

    #[test]
    fn adds_a_book() {
        let library = init_library();
        let id = library.add_book(book_draft()).unwrap();

        assert_eq!(id, 4);
        assert_eq!(library.get_all_books().len(), 4);
    }

    #[test]
    fn gets_a_book() {
        let book = init_library().get_book(1).unwrap();
        assert_eq!(book, book_draft().into_book(1));
    }

    #[test]
    fn missing_book_is_none() {
        assert!(init_library().get_book(999).is_none());
    }

    // TODO: Non numeric id

    #[test]
    fn rejects_invalid_genre() {
        assert!(matches!(
            Genre::try_from("nope"),
            Err(LibraryError::InvalidGenre(genre)) if genre == "nope"
        ));

        let mut json = book_json();
        json["genre"] = json!("nope");
        assert!(book_json_error(json).contains("'nope' is not a valid genre"));
    }

    #[test]
    fn rejects_empty_title() {
        for title in ["", "   "] {
            let draft = BookDraft {
                title: title.to_string(),
                ..book_draft()
            };
            let result = Library::new().add_book(draft);
            assert!(matches!(result, Err(LibraryError::EmptyField("title"))));
        }
    }

    #[test]
    fn limits_title_to_50_bytes() {
        let library = Library::new();

        let longest = BookDraft {
            title: "a".repeat(50),
            ..book_draft()
        };
        assert!(library.add_book(longest).is_ok());

        let too_long = BookDraft {
            title: "a".repeat(51),
            ..book_draft()
        };
        assert!(matches!(
            library.add_book(too_long),
            Err(LibraryError::TitleTooLong)
        ));
    }

    #[test]
    fn rejects_zero_pages() {
        let draft = BookDraft {
            page_count: 0,
            ..book_draft()
        };
        let result = Library::new().add_book(draft);
        assert!(matches!(result, Err(LibraryError::InvalidPageCount)));
    }

    #[test]
    fn rejects_missing_author() {
        let mut json = book_json();
        json.as_object_mut().unwrap().remove("author");
        assert!(book_json_error(json).contains("missing field `author`"));
    }

    #[test]
    fn rejects_missing_isbn() {
        let mut json = book_json();
        json.as_object_mut().unwrap().remove("isbn");
        assert!(book_json_error(json).contains("missing field `isbn`"));
    }

    #[test]
    fn rejects_bad_check_digit() {
        let draft = BookDraft {
            isbn: 9_780_441_172_718,
            ..book_draft()
        };
        let result = Library::new().add_book(draft);
        assert!(matches!(
            result,
            Err(LibraryError::InvalidIsbn(9_780_441_172_718))
        ));
    }

    #[test]
    fn rejects_short_isbn() {
        let draft = BookDraft {
            isbn: 978_044_117,
            ..book_draft()
        };
        let result = Library::new().add_book(draft);
        assert!(matches!(
            result,
            Err(LibraryError::InvalidIsbn(978_044_117))
        ));
    }

    #[test]
    fn rejects_isbn_as_string() {
        let mut json = book_json();
        json["isbn"] = json!("9780441172719");
        assert!(book_json_error(json).contains("invalid type: string"));
    }

    #[test]
    fn lists_all_books() {
        assert_eq!(book_ids(&init_library()), [1, 2, 3]);
    }

    #[test]
    fn updates_fields_and_stores_them() {
        let library = init_library();
        let original = library.get_book(1).unwrap();

        let patch = BookPatch {
            title: Some("Dune Messiah".to_string()),
            page_count: Some(350),
            ..BookPatch::default()
        };
        let updated = library.update_book(1, patch).unwrap();

        let expected = Book {
            title: "Dune Messiah".to_string(),
            page_count: 350,
            ..original
        };
        assert_eq!(updated, expected);
        assert_eq!(library.get_book(1), Some(expected));
    }

    #[test]
    fn empty_patch_changes_nothing() {
        let library = init_library();
        let original = library.get_book(1).unwrap();

        let updated = library.update_book(1, BookPatch::default()).unwrap();

        assert_eq!(updated, original);
        assert_eq!(library.get_book(1), Some(original));
    }

    #[test]
    fn patch_rejects_empty_title() {
        let library = init_library();
        let patch = BookPatch {
            title: Some(String::new()),
            ..BookPatch::default()
        };

        assert!(matches!(
            library.update_book(1, patch),
            Err(LibraryError::EmptyField("title"))
        ));
        assert_eq!(library.get_book(1).unwrap().title, "Dune");
    }

    // Fails until `BookPatch::validate` checks the title length.
    #[test]
    fn patch_rejects_long_title() {
        let patch = BookPatch {
            title: Some("a".repeat(51)),
            ..BookPatch::default()
        };
        let result = init_library().update_book(1, patch);
        assert!(matches!(result, Err(LibraryError::TitleTooLong)));
    }

    #[test]
    fn patch_rejects_zero_pages() {
        let library = init_library();
        let patch = BookPatch {
            page_count: Some(0),
            ..BookPatch::default()
        };

        assert!(matches!(
            library.update_book(1, patch),
            Err(LibraryError::InvalidPageCount)
        ));
        assert_eq!(library.get_book(1).unwrap().page_count, 612);
    }

    #[test]
    fn patch_rejects_invalid_genre() {
        let error = serde_json::from_value::<BookPatch>(json!({ "genre": "nope" })).unwrap_err();
        assert!(error.to_string().contains("'nope' is not a valid genre"));
    }

    #[test]
    fn patch_rejects_missing_book() {
        let result = init_library().update_book(999, BookPatch::default());
        assert!(matches!(result, Err(LibraryError::BookNotFound(999))));
    }

    #[test]
    fn deletes_a_book() {
        let library = init_library();

        let deleted = library.delete_book(1).unwrap();

        assert_eq!(deleted.id, 1);
        assert!(library.get_book(1).is_none());
        assert_eq!(book_ids(&library), [2, 3]);
    }

    #[test]
    fn cannot_delete_a_book_twice() {
        let library = init_library();
        library.delete_book(1).unwrap();

        assert!(matches!(
            library.delete_book(1),
            Err(LibraryError::BookNotFound(1))
        ));
    }

    // MEMBERS

    /// Tries to add a member. Returns the `Result` so error cases can use it too.
    fn add_member(library: &Library, name: &str, email: &str) -> Result<i64, LibraryError> {
        library.add_member(MemberDraft {
            email: email.to_string(),
            name: name.to_string(),
        })
    }

    #[test]
    fn adds_and_gets_a_member() {
        let library = Library::new();
        let id = add_member(&library, "Ana", "ana@example.com").unwrap();

        assert_eq!(id, 1);
        assert_eq!(
            library.get_member(id),
            Some(Member {
                id,
                email: "ana@example.com".to_string(),
                name: "Ana".to_string()
            })
        );
    }

    #[test]
    fn missing_member_is_none() {
        assert!(Library::new().get_member(999).is_none())
    }

    #[test]
    fn rejects_empty_email() {
        let result = add_member(&Library::new(), "Ana", "");
        assert!(matches!(result, Err(LibraryError::EmptyField("email"))));
    }

    #[test]
    fn rejects_empty_name() {
        let result = add_member(&Library::new(), "", "ana@example.com");
        assert!(matches!(result, Err(LibraryError::EmptyField("name"))));
    }

    #[test]
    fn rejects_missing_email() {
        let error = serde_json::from_value::<MemberDraft>(json!({ "name": "Ana" })).unwrap_err();
        assert!(error.to_string().contains("missing field `email`"));
    }

    #[test]
    fn rejects_missing_name() {
        let error = serde_json::from_value::<MemberDraft>(json!({ "email": "ana@example.com" }))
            .unwrap_err();
        assert!(error.to_string().contains("missing field `name`"));
    }

    #[test]
    fn rejects_duplicated_email() {
        let library = Library::new();
        add_member(&library, "Ana", "ana@example.com").unwrap();

        // Case and surrounding spaces are ignored.
        for email in ["ana@example.com", " ANA@example.com "] {
            assert!(matches!(
                add_member(&library, "Other Ana", email),
                Err(LibraryError::EmailAlreadyUsed(_))
            ));
        }
    }

    #[test]
    fn lists_members() {
        let library = Library::new();
        add_member(&library, "Ana", "ana@example.com").unwrap();
        add_member(&library, "Luis", "luis@example.com").unwrap();

        let mut names: Vec<String> = library
            .get_all_members()
            .into_iter()
            .map(|member| member.name)
            .collect();
        names.sort();

        assert_eq!(names, ["Ana", "Luis"]);
    }

    #[test]
    fn deletes_a_member() {
        let library = Library::new();
        let id = add_member(&library, "Ana", "ana@example.com").unwrap();

        assert_eq!(library.delete_member(id).unwrap().name, "Ana");
        assert!(library.get_member(id).is_none());
        assert!(matches!(
            library.delete_member(id),
            Err(LibraryError::MemberNotFound(_))
        ));
    }
}
