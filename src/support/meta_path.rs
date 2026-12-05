//! Meta paths (the PHP `CommentMetaPath`): lowercase dot notation, no digit-only segment.

use crate::error::CommentsError;

/// The segments of `path`, checked: `[a-z0-9_]+` each, dot-separated, none of them digits only
/// (a digit segment would read as a JSON array index on one engine and a key on another).
///
/// # Errors
///
/// [`CommentsError::InvalidMetaPath`] for anything else.
pub(crate) fn segments(path: &str) -> Result<Vec<&str>, CommentsError> {
    let invalid = || CommentsError::InvalidMetaPath { path: path.to_owned() };
    let segments: Vec<&str> = path.split('.').collect();
    for segment in &segments {
        if segment.is_empty()
            || !segment
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_')
            || segment.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Err(invalid());
        }
    }
    Ok(segments)
}

/// The JSON column path of `path` (`tickets.role` → `meta->tickets->role`).
///
/// # Errors
///
/// [`CommentsError::InvalidMetaPath`] unless the path is dot-separated segments of lowercase
/// letters, digits and underscores, none of them digits only.
pub fn column(path: &str) -> Result<String, CommentsError> {
    Ok(format!("meta->{}", segments(path)?.join("->")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_follow_the_php_rule() {
        assert_eq!(column("tickets.role").ok().as_deref(), Some("meta->tickets->role"));
        assert_eq!(column("a_1.b2").ok().as_deref(), Some("meta->a_1->b2"));
        for bad in ["Tickets.role", "a..b", ".a", "a.", "a.0", "0", "a-b", "a.b c", "", "é"] {
            assert!(column(bad).is_err(), "{bad}");
        }
    }
}
