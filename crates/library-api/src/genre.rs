use serde::{Deserialize, Serialize};

use super::error::LibraryError;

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_invalid_genre() {
        assert!(matches!(
            Genre::try_from("nope"),
            Err(LibraryError::InvalidGenre(genre)) if genre == "nope"
        ));
    }
}
