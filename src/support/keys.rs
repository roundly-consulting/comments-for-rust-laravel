//! Host model keys: the morph columns hold the type `COMMENTS_KEY_TYPE` names, chosen at build
//! time because a model's field types can't follow runtime config (an integer by default, a UUID
//! or ULID with the `uuid-keys` / `ulid-keys` feature).

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::CommentsError;

#[cfg(all(feature = "ulid-keys", feature = "uuid-keys"))]
compile_error!("enable one of the `ulid-keys` and `uuid-keys` features, not both");

/// The key of a subject, author, editor, mentioned or locked model as the `*_id` columns store
/// it: an integer, or a ULID / UUID with the `ulid-keys` / `uuid-keys` feature
/// (`COMMENTS_KEY_TYPE`).
#[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
pub type HostKey = i64;
/// The key of a host model (the `ulid-keys` feature): the framework's `Ulid`, bound, stored and
/// printed lower case as PHP's `HasUlids` writes it.
#[cfg(feature = "ulid-keys")]
pub type HostKey = laravel::str::Ulid;
/// The key of a host model (the `uuid-keys` feature).
#[cfg(feature = "uuid-keys")]
pub type HostKey = laravel::str::Uuid;

/// The host key type this build stores (`bigint`, `ulid` or `uuid`): what `COMMENTS_KEY_TYPE`
/// must say.
#[must_use]
pub const fn host_key_type() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ulid"
    } else if cfg!(feature = "uuid-keys") {
        "uuid"
    } else {
        "bigint"
    }
}

/// The key type in an error message: `integer`, `ULID` or `UUID`.
#[must_use]
pub(crate) const fn described() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "ULID"
    } else if cfg!(feature = "uuid-keys") {
        "UUID"
    } else {
        "integer"
    }
}

/// The translation key of [`CommentsError::UnsupportedKey`] for this build's key type.
#[must_use]
pub(crate) const fn unsupported_line() -> &'static str {
    if cfg!(feature = "ulid-keys") {
        "comments::keys.unsupported_ulid"
    } else if cfg!(feature = "uuid-keys") {
        "comments::keys.unsupported_uuid"
    } else {
        "comments::keys.unsupported_integer"
    }
}

/// `key` as this build's host key, only in its canonical spelling: an integer as `5` or `"5"`
/// (never `"05"`, `"+5"` or `" 5"`), a UUID in lowercase hyphenated form, a ULID all lower or all
/// upper case (never mixed; stored lower case). So one row never answers to many spellings.
#[must_use]
pub(crate) fn parse(key: &RefKey) -> Option<HostKey> {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        key.as_int()
    }
    #[cfg(feature = "uuid-keys")]
    {
        let RefKey::String(text) = key else {
            return None;
        };
        let parsed: HostKey = text.parse().ok()?;
        (parsed.to_string() == *text).then_some(parsed)
    }
    // All upper or all lower case: `Ulid`'s own `FromStr` reads mixed case too.
    #[cfg(feature = "ulid-keys")]
    {
        let RefKey::String(text) = key else {
            return None;
        };
        package_toolkit_for_rust_laravel::ulid::parse_one_case(text)
    }
}

/// A stored key as the reference key a model carries.
#[must_use]
#[allow(clippy::trivially_copy_pass_by_ref)] // `Copy` only under the default (integer) build
pub(crate) fn to_ref(id: &HostKey) -> RefKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        RefKey::Int(*id)
    }
    #[cfg(any(feature = "ulid-keys", feature = "uuid-keys"))]
    {
        RefKey::String(id.to_string())
    }
}

/// The key of `reference` as the columns store it.
///
/// # Errors
///
/// [`CommentsError::UnsupportedKey`] for a key this build doesn't store, or a non-canonical
/// spelling of one (`"05"`).
pub(crate) fn key_of(reference: &ModelRef) -> Result<HostKey, CommentsError> {
    parse(&reference.id).ok_or_else(|| CommentsError::UnsupportedKey(reference.clone()))
}

/// `reference` with its key as the columns store it (`"5"` → `5` in an integer build).
///
/// # Errors
///
/// [`CommentsError::UnsupportedKey`] as [`key_of`].
pub(crate) fn normalised(reference: &ModelRef) -> Result<ModelRef, CommentsError> {
    Ok(ModelRef::new(reference.kind.clone(), to_ref(&key_of(reference)?)))
}

/// The reference of the stored `kind` and `id` columns, when both are set.
pub(crate) fn stored(kind: Option<&String>, id: Option<&HostKey>) -> Option<ModelRef> {
    match (kind, id) {
        (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), to_ref(id))),
        _ => None,
    }
}

/// The `type|id` identity a mention is notified once per (the PHP `mentionedIdentity()`).
pub(crate) fn identity(kind: Option<&String>, id: Option<&HostKey>) -> Option<String> {
    match (kind, id) {
        (Some(kind), Some(id)) => Some(format!("{kind}|{id}")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    #[test]
    fn integer_keys_are_canonical() {
        assert_eq!(parse(&RefKey::Int(7)), Some(7));
        assert_eq!(parse(&RefKey::String("7".into())), Some(7));
        for spelling in ["05", "+5", " 5", "5 ", "-5", "abc", "9223372036854775808"] {
            assert_eq!(parse(&RefKey::String(spelling.into())), None, "{spelling}");
        }
        assert_eq!(to_ref(&9), RefKey::Int(9));
        assert_eq!((host_key_type(), described()), ("bigint", "integer"));
    }

    #[cfg(feature = "uuid-keys")]
    #[test]
    fn uuid_keys_are_canonical() {
        let spelled = "0193b6a2-6f1e-7c3a-9d2b-4c5e6f708192";
        let parsed = parse(&RefKey::String(spelled.into()));
        assert_eq!(parsed.map(|id| id.to_string()).as_deref(), Some(spelled));
        assert_eq!(parse(&RefKey::String(spelled.to_uppercase())), None);
        assert_eq!(parse(&RefKey::Int(5)), None);
        assert_eq!((host_key_type(), described()), ("uuid", "UUID"));
        assert_eq!(parsed.map(|id| to_ref(&id)), Some(RefKey::String(spelled.into())));
    }

    #[cfg(feature = "ulid-keys")]
    #[test]
    fn ulid_keys_are_canonical() {
        let spelled = "01hzy3m5q8v2n4k6r9t0w1x2y3";
        let parsed = parse(&RefKey::String(spelled.into()));
        assert_eq!(parsed.map(|id| id.to_string()).as_deref(), Some(spelled));
        assert_eq!(parse(&RefKey::String(spelled.to_uppercase())), parsed);
        assert_eq!(parse(&RefKey::String("01hZY3M5Q8V2N4K6R9T0W1X2Y3".into())), None);
        assert_eq!(parse(&RefKey::Int(5)), None);
        assert_eq!((host_key_type(), described()), ("ulid", "ULID"));
        assert_eq!(parsed.map(|id| to_ref(&id)), Some(RefKey::String(spelled.into())));
    }
}
