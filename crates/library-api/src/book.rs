use serde::{Deserialize, Serialize};

use super::{error::LibraryError, genre::Genre};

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
    pub(super) fn validate(&self) -> Result<(), LibraryError> {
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

    pub(super) fn into_book(self, id: i64) -> Book {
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
    pub(super) fn validate(&self) -> Result<(), LibraryError> {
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

    pub(super) fn apply_to(self, book: &mut Book) {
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

#[cfg(test)]
mod tests {
    use super::super::test_support::book_draft;
    use super::*;
    use serde_json::{Value, json};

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

    // DRAFT

    #[test]
    fn accepts_valid_draft() {
        assert!(book_draft().validate().is_ok());
    }

    #[test]
    fn rejects_empty_title() {
        for title in ["", "   "] {
            let draft = BookDraft {
                title: title.to_string(),
                ..book_draft()
            };
            assert!(matches!(
                draft.validate(),
                Err(LibraryError::EmptyField("title"))
            ));
        }
    }

    #[test]
    fn limits_title_to_50_bytes() {
        let longest = BookDraft {
            title: "a".repeat(50),
            ..book_draft()
        };
        assert!(longest.validate().is_ok());

        let too_long = BookDraft {
            title: "a".repeat(51),
            ..book_draft()
        };
        assert!(matches!(
            too_long.validate(),
            Err(LibraryError::TitleTooLong)
        ));
    }

    #[test]
    fn rejects_zero_pages() {
        let draft = BookDraft {
            page_count: 0,
            ..book_draft()
        };
        assert!(matches!(
            draft.validate(),
            Err(LibraryError::InvalidPageCount)
        ));
    }

    #[test]
    fn rejects_invalid_isbn() {
        let draft = BookDraft {
            isbn: 9_780_441_172_718,
            ..book_draft()
        };
        assert!(matches!(
            draft.validate(),
            Err(LibraryError::InvalidIsbn(9_780_441_172_718))
        ));
    }

    #[test]
    fn checks_isbn_digit_and_length() {
        assert!(BookDraft::validate_isbn(9_780_441_172_719));
        // Wrong check digit.
        assert!(!BookDraft::validate_isbn(9_780_441_172_718));
        // Too short.
        assert!(!BookDraft::validate_isbn(978_044_117));
    }

    // DRAFT JSON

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
    fn rejects_isbn_as_string() {
        let mut json = book_json();
        json["isbn"] = json!("9780441172719");
        assert!(book_json_error(json).contains("invalid type: string"));
    }

    #[test]
    fn rejects_invalid_genre() {
        let mut json = book_json();
        json["genre"] = json!("nope");
        assert!(book_json_error(json).contains("'nope' is not a valid genre"));
    }

    // PATCH

    #[test]
    fn patch_rejects_empty_title() {
        let patch = BookPatch {
            title: Some(String::new()),
            ..BookPatch::default()
        };
        assert!(matches!(
            patch.validate(),
            Err(LibraryError::EmptyField("title"))
        ));
    }

    #[test]
    fn patch_rejects_long_title() {
        let patch = BookPatch {
            title: Some("a".repeat(51)),
            ..BookPatch::default()
        };
        assert!(matches!(patch.validate(), Err(LibraryError::TitleTooLong)));
    }

    #[test]
    fn patch_rejects_zero_pages() {
        let patch = BookPatch {
            page_count: Some(0),
            ..BookPatch::default()
        };
        assert!(matches!(
            patch.validate(),
            Err(LibraryError::InvalidPageCount)
        ));
    }

    #[test]
    fn patch_rejects_invalid_genre() {
        let error = serde_json::from_value::<BookPatch>(json!({ "genre": "nope" })).unwrap_err();
        assert!(error.to_string().contains("'nope' is not a valid genre"));
    }
}
