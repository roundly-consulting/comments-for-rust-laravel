//! Host model keys: the morph columns are integers (`COMMENTS_KEY_TYPE=bigint`).

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::error::CommentsError;

/// The integer key of `reference`: a string spelling an integer (`"05"`, `"+5"`, `"5 "`) reads
/// as that integer, as PHP's loose key comparison does.
///
/// # Errors
///
/// [`CommentsError::UnsupportedKey`] for a key that isn't an integer.
pub(crate) fn key_of(reference: &ModelRef) -> Result<i64, CommentsError> {
    match &reference.id {
        RefKey::Int(id) => Ok(*id),
        RefKey::String(id) => id
            .trim()
            .parse::<i64>()
            .map_err(|_| CommentsError::UnsupportedKey(reference.clone())),
    }
}

/// `reference` with its key normalised to the integer the columns store.
///
/// # Errors
///
/// [`CommentsError::UnsupportedKey`] for a key that isn't an integer.
pub(crate) fn normalised(reference: &ModelRef) -> Result<ModelRef, CommentsError> {
    Ok(ModelRef::new(reference.kind.clone(), key_of(reference)?))
}

/// The reference of the stored `kind` and `id` columns, when both are set.
pub(crate) fn stored(kind: Option<&String>, id: Option<i64>) -> Option<ModelRef> {
    match (kind, id) {
        (Some(kind), Some(id)) => Some(ModelRef::new(kind.clone(), id)),
        _ => None,
    }
}

/// The `type|id` identity a mention is notified once per (the PHP `mentionedIdentity()`).
pub(crate) fn identity(kind: Option<&String>, id: Option<i64>) -> Option<String> {
    match (kind, id) {
        (Some(kind), Some(id)) => Some(format!("{kind}|{id}")),
        _ => None,
    }
}
