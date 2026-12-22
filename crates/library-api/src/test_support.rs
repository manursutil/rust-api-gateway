use super::{book::BookDraft, genre::Genre};

/// A valid draft. Tests can override single fields to make it invalid.
pub(super) fn book_draft() -> BookDraft {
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
