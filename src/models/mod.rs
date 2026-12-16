//! The package's models.

mod comment;
mod comment_lock;
mod comment_mention;
mod comment_revision;

pub use comment::{Comment, CommentFactory};
pub use comment_lock::{CommentLock, CommentLockFactory};
pub use comment_mention::{CommentMention, CommentMentionFactory};
pub use comment_revision::{CommentRevision, CommentRevisionFactory};

use laravel::model::Faker;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::support::keys::{self, HostKey};

/// The morph name and key of `model`, as the columns store it.
///
/// # Panics
///
/// When the key isn't one this build stores ([`HostKey`]): a factory state is test code.
fn parts(model: &ModelRef) -> (String, HostKey) {
    match keys::parse(&model.id) {
        Some(id) => (model.kind.clone(), id),
        None => panic!(
            "the comments columns hold {} keys, [{}#{}] given",
            keys::described(),
            model.kind,
            model.id
        ),
    }
}

/// A random host key for a factory default.
#[allow(clippy::needless_pass_by_ref_mut, unused_variables)] // the integer build draws from `fake`
fn fake_key(fake: &mut Faker) -> HostKey {
    #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
    {
        fake.number(1..=i64::from(i32::MAX))
    }
    #[cfg(feature = "uuid-keys")]
    {
        laravel::str::uuid7()
    }
    #[cfg(feature = "ulid-keys")]
    {
        laravel::str::ulid().into()
    }
}
