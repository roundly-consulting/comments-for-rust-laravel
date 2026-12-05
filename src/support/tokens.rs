//! Inline media tokens (the PHP `CommentBodyMediaRenderer`'s
//! `\[media:([0-9a-fA-F-]{36})(?:\|([\w-]+))?\]`, ASCII `\w`).

/// One `[media:UUID]` / `[media:UUID|variant]` token in a body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Token {
    /// Where it starts, in bytes.
    pub start: usize,
    /// Where it ends (exclusive), in bytes.
    pub end: usize,
    /// The 36-character UUID, as written.
    pub uuid: String,
    /// The variant, `""` when the token names none.
    pub variant: String,
}

fn uuid_byte(byte: u8) -> bool {
    byte.is_ascii_hexdigit() || byte == b'-'
}

fn variant_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-'
}

/// The token starting at `at`, if one does.
fn token_at(bytes: &[u8], at: usize) -> Option<Token> {
    const OPEN: &[u8] = b"[media:";
    if !bytes.get(at..)?.starts_with(OPEN) {
        return None;
    }
    let uuid_start = at + OPEN.len();
    let uuid_end = uuid_start + 36;
    if !bytes.get(uuid_start..uuid_end)?.iter().all(|byte| uuid_byte(*byte)) {
        return None;
    }
    let uuid = String::from_utf8_lossy(&bytes[uuid_start..uuid_end]).into_owned();
    match bytes.get(uuid_end)? {
        b']' => Some(Token {
            start: at,
            end: uuid_end + 1,
            uuid,
            variant: String::new(),
        }),
        b'|' => {
            let variant_start = uuid_end + 1;
            let mut variant_end = variant_start;
            while bytes.get(variant_end).is_some_and(|byte| variant_byte(*byte)) {
                variant_end += 1;
            }
            (variant_end > variant_start && bytes.get(variant_end) == Some(&b']')).then(|| Token {
                start: at,
                end: variant_end + 1,
                uuid: uuid.clone(),
                variant: String::from_utf8_lossy(&bytes[variant_start..variant_end]).into_owned(),
            })
        }
        _ => None,
    }
}

/// Every token in `body`, left to right, never overlapping.
pub(crate) fn tokens(body: &str) -> Vec<Token> {
    let bytes = body.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        match token_at(bytes, at) {
            Some(token) => {
                at = token.end;
                found.push(token);
            }
            None => at += 1,
        }
    }
    found
}

/// The unique UUIDs the tokens of `body` reference, in order of first appearance.
pub fn extract_uuids(body: &str) -> Vec<String> {
    let mut uuids: Vec<String> = Vec::new();
    for token in tokens(body) {
        if !uuids.contains(&token.uuid) {
            uuids.push(token.uuid);
        }
    }
    uuids
}

/// `body` with every token replaced by `render(token)`.
pub(crate) fn replace(body: &str, mut render: impl FnMut(&Token) -> String) -> String {
    let mut out = String::with_capacity(body.len());
    let mut last = 0;
    for token in tokens(body) {
        out.push_str(&body[last..token.start]);
        out.push_str(&render(&token));
        last = token.end;
    }
    out.push_str(&body[last..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const UUID: &str = "0a1b2c3d-4e5f-4a6b-8c7d-9e0f1a2b3c4d";

    #[test]
    fn tokens_follow_the_php_pattern() {
        let body =
            format!("See [media:{UUID}] and [media:{UUID}|thumb], not [media:123] nor [media:{UUID}|bad variant].");
        assert_eq!(extract_uuids(&body), [UUID]);
        assert_eq!(
            replace(&body, |_| String::new()),
            format!("See  and , not [media:123] nor [media:{UUID}|bad variant].")
        );
        assert_eq!(tokens(&format!("[media:{UUID}|]")), []);
        assert_eq!(tokens(&format!("[[media:{UUID}]")).len(), 1);
    }
}
