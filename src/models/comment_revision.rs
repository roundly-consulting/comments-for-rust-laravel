use laravel::model::{BelongsTo, Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::models::Comment;
use crate::support::keys;

/// One edit of a comment (`COMMENTS_EDIT_HISTORY`): the body that edit replaced, who made it and
/// when. Revisions number from 1 per comment.
#[model]
pub struct CommentRevision {
    /// The key.
    pub id: i64,
    /// The comment.
    pub comment_id: i64,
    /// Its number in the comment's history, from 1.
    pub revision: i64,
    /// The body the edit replaced.
    pub body: String,
    /// The editor's morph name.
    pub editor_type: Option<String>,
    /// The editor's key.
    pub editor_id: Option<crate::support::keys::HostKey>,
    /// When the edit was made.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,

    /// The comment, when loaded.
    #[belongs_to]
    #[serde(skip)]
    pub comment: BelongsTo<Comment>,
}

impl CommentRevision {
    /// Who made the edit, when known.
    #[must_use]
    pub fn editor(&self) -> Option<ModelRef> {
        keys::stored(self.editor_type.as_ref(), self.editor_id.as_ref())
    }

    /// When the edit was made (the PHP `editedAt()`).
    #[must_use]
    pub fn edited_at(&self) -> Option<Timestamp> {
        self.created_at
    }
}

/// Builds revision 1 of a new comment (the PHP `CommentRevisionFactory`).
#[factory(CommentRevision)]
pub struct CommentRevisionFactory;

impl CommentRevisionFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<CommentRevision> {
        create!(CommentRevision {
            comment: Comment::factory(),
            revision: 1,
            body: fake.sentence(),
        })
    }

    /// Of `comment`.
    #[must_use]
    pub fn on(self, comment: &Comment) -> Self {
        let id = comment.id;
        self.state(move |revision, _| revision.comment_id(id))
    }

    /// Numbered `revision`.
    #[must_use]
    pub fn number(self, revision: i64) -> Self {
        self.state(move |row, _| row.revision(revision))
    }

    /// Made by `editor`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key.
    #[must_use]
    pub fn by(self, editor: &ModelRef) -> Self {
        let (kind, id) = super::parts(editor);
        self.state(move |revision, _| revision.editor_type(Some(kind.clone())).editor_id(Some(id)))
    }
}
