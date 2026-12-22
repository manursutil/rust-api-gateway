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
    /// Reading or writing JSON failed.
    Json(serde_json::Error),
    /// No book has this id
    BookNotFound(i64),
}

impl fmt::Display for LibraryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidGenre(value) => write!(f, "'{value}' is not a valid genre"),
            Self::EmptyField(field) => write!(f, "{field} must not be empty"),
            Self::InvalidPageCount => write!(f, "page count must be greater than zero"),
            Self::Json(error) => write!(f, "JSON error: {error}"),
            Self::BookNotFound(id) => write!(f, "no book with id {id}"),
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
    pub title: String,
    pub author: String,
    pub language: String,
    pub page_count: u32,
    pub publisher: String,
    pub genre: Genre,
}

/// A book that has not been assigned an id yet.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct BookDraft {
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

        Ok(())
    }

    fn into_book(self, id: i64) -> Book {
        Book {
            id,
            title: self.title,
            author: self.author,
            language: self.language,
            page_count: self.page_count,
            publisher: self.publisher,
            genre: self.genre,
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

/// The library's data, also used as its JSON representation.
#[derive(Debug, Serialize, Deserialize)]
struct LibraryState {
    books: HashMap<i64, Book>,
    next_id: i64,
}

impl Default for LibraryState {
    fn default() -> Self {
        Self {
            books: HashMap::new(),
            next_id: 1,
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
    pub fn add(&self, draft: BookDraft) -> Result<i64, LibraryError> {
        draft.validate()?;

        let mut state = self.state.lock().unwrap();

        let id = state.next_id;
        state.next_id += 1;

        state.books.insert(id, draft.into_book(id));

        Ok(id)
    }

    /// Returns a copy of the stored book
    pub fn get(&self, id: i64) -> Option<Book> {
        self.state.lock().unwrap().books.get(&id).cloned()
    }

    /// Returns a vector containing all the books in the library.
    pub fn get_all(&self) -> Vec<Book> {
        self.state.lock().unwrap().books.values().cloned().collect()
    }

    /// Applies a patch to a book, returning the updated copy.
    pub fn update(&self, id: i64, patch: BookPatch) -> Result<Book, LibraryError> {
        patch.validate()?;

        let mut state = self.state.lock().unwrap();
        let book = state
            .books
            .get_mut(&id)
            .ok_or(LibraryError::BookNotFound(id))?;

        patch.apply_to(book);

        Ok(book.clone())
    }

    /// Deletes book form the library and returns it if Ok.
    pub fn delete(&self, id: i64) -> Result<Book, LibraryError> {
        let deleted_book = self.state.lock().unwrap().books.remove(&id);
        match deleted_book {
            Some(book) => Ok(book),
            None => Err(LibraryError::BookNotFound(id)),
        }
    }
}
