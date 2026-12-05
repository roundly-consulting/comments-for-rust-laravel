//! The package's models.

mod comment;
mod comment_lock;
mod comment_mention;
mod comment_revision;

pub use comment::{Comment, CommentFactory};
pub use comment_lock::{CommentLock, CommentLockFactory};
pub use comment_mention::{CommentMention, CommentMentionFactory};
pub use comment_revision::{CommentRevision, CommentRevisionFactory};

use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

/// The morph name and integer key of `model`.
///
/// # Panics
///
/// When the key isn't an integer: a factory state is test code, and the comments columns hold
/// integer keys.
fn parts(model: &ModelRef) -> (String, i64) {
    match model.id {
        RefKey::Int(id) => (model.kind.clone(), id),
        RefKey::String(ref id) => match id.trim().parse::<i64>() {
            Ok(id) => (model.kind.clone(), id),
            Err(error) => panic!(
                "the comments columns hold integer keys, [{}#{id}] given: {error}",
                model.kind
            ),
        },
    }
}
