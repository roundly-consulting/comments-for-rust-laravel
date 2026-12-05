//! The blocklist (the PHP `Blocklist`): plain entries match case-insensitively as whole words
//! (`/\bWORD\b/iu`), delimited entries (`/f+ree/i`) are patterns.
//!
//! A delimited entry follows PCRE's rules: a delimiter that isn't alphanumeric, a backslash or
//! whitespace, the matching closing delimiter (`)`, `]`, `}`, `>` for a bracket), then flags. An
//! entry PCRE wouldn't take as a pattern (no closing delimiter, an unknown flag) is a word, as in
//! PHP. Without the `u` flag a pattern runs over bytes with ASCII classes, as PCRE does; with it,
//! over characters with Unicode classes. The `regex` crate has no backreferences or lookaround: an
//! entry using them can't compile, and the application refuses to boot rather than quietly
//! treating it as a word.

use std::sync::{Arc, LazyLock, PoisonError, RwLock};

use package_toolkit_for_rust_laravel::config::ConfigError;
use regex::bytes::{Regex, RegexBuilder};

use crate::config::CommentsConfig;
use crate::enums::CommentStatus;
use crate::error::CommentsError;

/// The compiled blocklist.
#[derive(Debug, Clone, Default)]
pub(crate) struct Blocklist {
    matchers: Vec<Regex>,
}

/// The last compiled list, keyed by its raw setting so a scoped setting never sees another's.
type Cached = Option<(String, Arc<Blocklist>)>;

static CACHE: LazyLock<RwLock<Cached>> = LazyLock::new(RwLock::default);

/// A delimited entry, split: the pattern and its flags.
fn delimited(entry: &str) -> Option<(&str, &str)> {
    if entry.chars().count() < 2 {
        return None;
    }
    let open = entry.chars().next()?;
    if open.is_alphanumeric() || open == '\\' || open.is_whitespace() {
        return None;
    }
    let close = match open {
        '(' => ')',
        '[' => ']',
        '{' => '}',
        '<' => '>',
        other => other,
    };
    let body = &entry[open.len_utf8()..];
    let mut depth = 0_usize;
    let mut escaped = false;
    for (at, character) in body.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if character == '\\' {
            escaped = true;
        } else if character == close && depth == 0 {
            return Some((&body[..at], &body[at + close.len_utf8()..]));
        } else if close != open && character == close {
            depth -= 1;
        } else if close != open && character == open {
            depth += 1;
        }
    }
    None
}

/// The pattern of a delimited entry, or `None` when PCRE wouldn't take it as one.
fn pattern(entry: &str) -> Option<Result<Regex, regex::Error>> {
    let (pattern, flags) = delimited(entry)?;
    let mut unicode = false;
    let mut inline = String::new();
    let mut anchored = false;
    for flag in flags.chars() {
        match flag {
            'i' | 'm' | 's' | 'x' | 'U' => inline.push(flag),
            'u' => unicode = true,
            'A' => anchored = true,
            // Dollar-end-only (bodies are trimmed, so `$` never meets a final newline), and the
            // study / extra / duplicate-name / no-auto-capture switches: nothing to match on.
            // PCRE also skips whitespace between the flags.
            'D' | 'S' | 'X' | 'J' | 'n' | ' ' | '\n' | '\r' => {}
            // PCRE warns and fails on any other flag; PHP then takes the entry as a word.
            _ => return None,
        }
    }
    let mut source = String::new();
    if !unicode {
        source.push_str("(?-u)");
    }
    if !inline.is_empty() {
        source.push_str("(?");
        source.push_str(&inline);
        source.push(')');
    }
    if anchored {
        source.push_str("\\A(?:");
        source.push_str(pattern);
        source.push(')');
    } else {
        source.push_str(pattern);
    }
    Some(RegexBuilder::new(&source).unicode(unicode).build())
}

fn word(entry: &str) -> Result<Regex, regex::Error> {
    RegexBuilder::new(&format!(r"(?i)\b{}\b", regex::escape(entry))).build()
}

impl Blocklist {
    /// Compiles `entries`.
    ///
    /// # Errors
    ///
    /// An entry the regex engine can't compile.
    pub(crate) fn compile(entries: &[String]) -> Result<Self, ConfigError> {
        let mut matchers = Vec::with_capacity(entries.len());
        for entry in entries {
            let compiled = pattern(entry).unwrap_or_else(|| word(entry));
            matchers.push(compiled.map_err(|error| {
                ConfigError::invalid(
                    "comments.blocklist",
                    entry,
                    format!("a pattern the regex engine can compile ({error})"),
                )
            })?);
        }
        Ok(Self { matchers })
    }

    /// The blocklist in force.
    pub(crate) fn current() -> Result<Arc<Self>, CommentsError> {
        let settings = CommentsConfig::current();
        let raw = settings.blocklist.clone();
        if let Some((key, cached)) = CACHE.read().unwrap_or_else(PoisonError::into_inner).as_ref()
            && *key == raw
        {
            return Ok(Arc::clone(cached));
        }
        let compiled = Arc::new(Self::compile(&settings.blocklist()?)?);
        *CACHE.write().unwrap_or_else(PoisonError::into_inner) = Some((raw, Arc::clone(&compiled)));
        Ok(compiled)
    }

    /// Whether `body` matches any entry.
    pub(crate) fn matches(&self, body: &str) -> bool {
        self.matchers.iter().any(|matcher| matcher.is_match(body.as_bytes()))
    }

    /// The status a blocklisted `body` is held at (`None` for a clean one).
    ///
    /// # Errors
    ///
    /// [`CommentsError::Rejected`] for a blocklisted body under the `reject` action.
    pub(crate) fn held_status(&self, body: &str) -> Result<Option<CommentStatus>, CommentsError> {
        if !self.matches(body) {
            return Ok(None);
        }
        match CommentsConfig::current().blocklist_action()?.held_status() {
            Some(status) => Ok(Some(status)),
            None => Err(CommentsError::Rejected),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(entries: &[&str]) -> Blocklist {
        let entries: Vec<String> = entries.iter().map(|entry| (*entry).to_owned()).collect();
        Blocklist::compile(&entries).unwrap_or_default()
    }

    #[test]
    fn entries_match_like_pcre() {
        let list = list(&["spam", "f*ck", "/f+ree/i", "/^start/m", "Ölfass", "a.b", "/unclosed("]);
        for (body, expected) in [
            ("This is SPAM!", true),
            ("spammer here", false),
            ("Free stuff", true),
            ("ffffree", true),
            ("go f*ck yourself", true),
            ("das ölfass", true),
            ("aXb", false),
            ("a.b c", true),
            ("line\nstart", true),
            ("line\nrestart", false),
            ("café spam", true),
            ("/unclosed( it", false),
        ] {
            assert_eq!(list.matches(body), expected, "{body}");
        }
    }

    #[test]
    fn delimiters_and_flags_follow_pcre() {
        assert!(list(&["{a(b)c}"]).matches("xabcx"));
        assert!(list(&["#é#u"]).matches("café"));
        assert!(list(&["/x/A"]).matches("xy"));
        assert!(!list(&["/x/A"]).matches("yx"));
        // An unknown flag: a word, as in PHP.
        assert!(!list(&["/x/q"]).matches("a /x/q b"));
        assert!(Blocklist::compile(&["/(a)\\1/".to_owned()]).is_err());
    }
}
