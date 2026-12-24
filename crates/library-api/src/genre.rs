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

impl From<Genre> for String {
    fn from(genre: Genre) -> Self {
        match genre {
            Genre::Fantasy => "fantasy".to_string(),
            Genre::ScienceFiction => "science-fiction".to_string(),
            Genre::Mystery => "mystery".to_string(),
            Genre::Thriller => "thriller".to_string(),
            Genre::Horror => "horror".to_string(),
            Genre::Romance => "romance".to_string(),
            Genre::HistoricalFiction => "historical-fiction".to_string(),
            Genre::Biography => "biography".to_string(),
            Genre::History => "history".to_string(),
            Genre::SelfHelp => "self-help".to_string(),
            Genre::Poetry => "poetry".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL_GENRES: [Genre; 11] = [
        Genre::Fantasy,
        Genre::ScienceFiction,
        Genre::Mystery,
        Genre::Thriller,
        Genre::Horror,
        Genre::Romance,
        Genre::HistoricalFiction,
        Genre::Biography,
        Genre::History,
        Genre::SelfHelp,
        Genre::Poetry,
    ];

    #[test]
    fn rejects_invalid_genre() {
        assert!(matches!(
            Genre::try_from("nope"),
            Err(LibraryError::InvalidGenre(genre)) if genre == "nope"
        ));
    }

    #[test]
    fn genre_round_trips_through_string() {
        for genre in ALL_GENRES {
            let name = String::from(genre);
            let parsed = Genre::try_from(name.as_str())
                .unwrap_or_else(|_| panic!("failed to parse {name:?} back into {genre:?}"));

            assert_eq!(parsed, genre);
        }
    }
}
