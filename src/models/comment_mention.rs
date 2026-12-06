use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::models::Comment;
use crate::support::keys;

/// One `@handle` in a comment, linked to the model it resolved to (if any), and when that model
/// was notified.
#[model]
pub struct CommentMention {
    /// The key.
    pub id: i64,
    /// The comment.
    pub comment_id: i64,
    /// The handle, without the `@`.
    pub handle: String,
    /// The mentioned model's morph name.
    pub mentionable_type: Option<String>,
    /// The mentioned model's key.
    pub mentionable_id: Option<crate::support::keys::HostKey>,
    /// When the mentioned model was notified.
    pub notified_at: Option<Timestamp>,
    /// When it was stored.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,

    /// The comment, when loaded.
    #[belongs_to]
    #[serde(skip)]
    pub comment: BelongsTo<Comment>,
}

impl CommentMention {
    /// The mentioned model, when the handle resolved to one.
    #[must_use]
    pub fn mentionable(&self) -> Option<ModelRef> {
        keys::stored(self.mentionable_type.as_ref(), self.mentionable_id.as_ref())
    }

    /// `type|key` of the mentioned model: who is notified once (the PHP `mentionedIdentity()`).
    #[must_use]
    pub fn mentioned_identity(&self) -> Option<String> {
        keys::identity(self.mentionable_type.as_ref(), self.mentionable_id.as_ref())
    }
}

/// Builds mentions on a new comment (the PHP `CommentMentionFactory`).
#[factory(CommentMention)]
pub struct CommentMentionFactory;

impl CommentMentionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<CommentMention> {
        create!(CommentMention {
            comment: Comment::factory(),
            handle: fake.user_name(),
        })
    }

    /// On `comment`.
    #[must_use]
    pub fn on(self, comment: &Comment) -> Self {
        let id = comment.id;
        self.state(move |mention, _| mention.comment_id(id))
    }
}
