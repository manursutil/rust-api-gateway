use serde::{Deserialize, Serialize};

use super::error::LibraryError;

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
    pub(super) fn validate(&self) -> Result<(), LibraryError> {
        for (name, value) in [("email", &self.email), ("name", &self.name)] {
            if value.trim().is_empty() {
                return Err(LibraryError::EmptyField(name));
            }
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
}
