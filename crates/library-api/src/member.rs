use serde::{Deserialize, Serialize};
use sqlx::prelude::FromRow;

use super::error::LibraryError;

#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize, FromRow)]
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
    pub(super) fn validate(&self) -> Result<(), LibraryError> {
        for (name, value) in [("email", &self.email), ("name", &self.name)] {
            if value.trim().is_empty() {
                return Err(LibraryError::EmptyField(name));
            }
        }
        if self.email.chars().count() > 254 {
            return Err(LibraryError::TooLong("email"));
        }
        if self.name.chars().count() > 254 {
            return Err(LibraryError::TooLong("name"));
        }
        Ok(())
    }

    pub(super) fn into_member(self, id: i64) -> Member {
        Member {
            id,
            email: self.email.trim().to_string(),
            name: self.name,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn email_with_char_count(count: usize) -> String {
        let domain = "@example.com";
        format!("{}{domain}", "é".repeat(count - domain.len()))
    }

    fn member_draft(name: &str, email: &str) -> MemberDraft {
        MemberDraft {
            email: email.to_string(),
            name: name.to_string(),
        }
    }

    #[test]
    fn rejects_empty_email() {
        assert!(matches!(
            member_draft("Ana", "").validate(),
            Err(LibraryError::EmptyField("email"))
        ));
    }

    #[test]
    fn rejects_empty_name() {
        assert!(matches!(
            member_draft("", "ana@example.com").validate(),
            Err(LibraryError::EmptyField("name"))
        ));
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
    fn rejects_name_too_long() {
        let name = "a".repeat(255);
        assert!(matches!(
            member_draft(&name, "ana@example.com").validate(),
            Err(LibraryError::TooLong("name"))
        ));
    }

    #[test]
    fn rejects_email_too_long() {
        let email = email_with_char_count(255);
        assert!(matches!(
            member_draft("Ana", &email).validate(),
            Err(LibraryError::TooLong("email"))
        ));
    }

    #[test]
    fn name_at_char_length_is_ok() {
        // 254 chars but 508 bytes: fails if the limit is ever checked with `len()`.
        let name = "é".repeat(254);
        assert!(member_draft(&name, "ana@example.com").validate().is_ok());
    }

    #[test]
    fn email_at_char_length_is_ok() {
        let email = email_with_char_count(254);
        assert!(member_draft("Ana", &email).validate().is_ok());
    }
}
