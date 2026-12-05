//! The body rules writing and editing share.

use crate::config::CommentsConfig;
use crate::error::CommentsError;

/// PHP's `trim()` set: space, tab, newline, carriage return, NUL and vertical tab, never other
/// Unicode whitespace.
pub(crate) fn php_trim(body: &str) -> &str {
    body.trim_matches([' ', '\t', '\n', '\r', '\0', '\x0B'])
}

/// The trimmed body, refused when empty or longer than `COMMENTS_MAX_LENGTH` characters.
pub(crate) fn body(body: &str) -> Result<String, CommentsError> {
    let trimmed = php_trim(body);
    if trimmed.is_empty() {
        return Err(CommentsError::EmptyBody);
    }
    let max = CommentsConfig::current().max_length()?;
    if trimmed.chars().count() > max {
        return Err(CommentsError::BodyTooLong { max });
    }
    Ok(trimmed.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trim_follows_php() {
        assert_eq!(php_trim(" \t\n\r\0\x0Bhi \u{a0}"), "hi \u{a0}");
    }
}
