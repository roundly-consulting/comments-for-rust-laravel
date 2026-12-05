//! The `@handle` parser (the PHP `(?<!\w)@([A-Za-z0-9_](?:[A-Za-z0-9_.-]*[A-Za-z0-9_])?)` over
//! bytes): a handle may carry `.` and `-` inside it but ends on a letter, digit or underscore,
//! so the full stop of "thanks @alice." isn't part of it, and an `@` right after a word
//! character (an email address) starts none.

fn word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// The unique handles in `body`, in order of first appearance (case-sensitive).
pub(crate) fn handles(body: &str) -> Vec<String> {
    let bytes = body.as_bytes();
    let mut found: Vec<String> = Vec::new();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] != b'@' || (at > 0 && word(bytes[at - 1])) {
            at += 1;
            continue;
        }
        let start = at + 1;
        if start >= bytes.len() || !word(bytes[start]) {
            at += 1;
            continue;
        }
        // The longest run of handle characters, cut back to its last word character.
        let mut run_end = start + 1;
        while run_end < bytes.len() && (word(bytes[run_end]) || bytes[run_end] == b'.' || bytes[run_end] == b'-') {
            run_end += 1;
        }
        let mut end = run_end;
        while end > start + 1 && !word(bytes[end - 1]) {
            end -= 1;
        }
        // Every byte in start..end is ASCII, so the slice is valid UTF-8.
        let handle = String::from_utf8_lossy(&bytes[start..end]).into_owned();
        if !found.contains(&handle) {
            found.push(handle);
        }
        at = end;
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_follow_the_php_pattern() {
        assert_eq!(handles("hi @alice."), ["alice"]);
        assert_eq!(handles("@bob-smith, @c_d and @e.f"), ["bob-smith", "c_d", "e.f"]);
        assert_eq!(handles("mail me at a@b.com"), Vec::<String>::new());
        assert_eq!(handles("@@x"), ["x"]);
        assert_eq!(handles("@a.b.c... done"), ["a.b.c"]);
        assert_eq!(handles("@-bad @_ok @.dot"), ["_ok"]);
        assert_eq!(handles("@über @x"), ["x"]);
        assert_eq!(handles("dup @a @a @A"), ["a", "A"]);
        assert_eq!(handles("@9lives @x-"), ["9lives", "x"]);
        assert_eq!(handles("é@x"), ["x"]);
        assert_eq!(handles("trailing @"), Vec::<String>::new());
    }
}
