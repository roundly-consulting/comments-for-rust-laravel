//! The fluent writer (the PHP `CommentBuilder`).

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::data::{Meta, WriteComment};
use crate::error::CommentsError;
use crate::models::Comment;

/// A comment being put together, posted through [`comments()`](crate::comments) so a
/// [`CommentsFake`](crate::CommentsFake) records it:
///
/// ```ignore
/// let comment = comments::on(ModelRef::of(&post)).by(ModelRef::of(&user)).body("Nice!").post().await?;
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct CommentBuilder {
    data: WriteComment,
}

impl CommentBuilder {
    /// A comment on `commentable`.
    pub fn new(commentable: ModelRef) -> Self {
        Self {
            data: WriteComment::new(commentable, ""),
        }
    }

    /// Written by `author` (the PHP `as()`).
    pub fn by(mut self, author: ModelRef) -> Self {
        self.data.author = Some(author);
        self
    }

    /// The text.
    pub fn body(mut self, body: impl Into<String>) -> Self {
        self.data.body = body.into();
        self
    }

    /// Shown to the public (or not) once approved.
    pub fn visible(mut self, visible: bool) -> Self {
        self.data.visible = visible;
        self
    }

    /// A reply to `parent`.
    pub fn reply(mut self, parent: &Comment) -> Self {
        self.data.parent = Some(parent.clone());
        self
    }

    /// Metadata, stored in the `meta` JSON column. Repeated calls merge: a later call's top-level
    /// keys replace earlier ones, other keys stay. Namespace your keys (`{"tickets": {…}}`) so
    /// packages writing to the same comment never collide.
    pub fn meta(mut self, meta: Meta) -> Self {
        self.data.meta.merge(meta);
        self
    }

    /// What will be written.
    #[must_use]
    pub fn data(&self) -> &WriteComment {
        &self.data
    }

    /// Writes it.
    ///
    /// # Errors
    ///
    /// See [`CommentsApi::write`](crate::CommentsApi::write).
    pub async fn post(self) -> Result<Comment, CommentsError> {
        crate::comments().await?.write(self.data).await
    }
}
