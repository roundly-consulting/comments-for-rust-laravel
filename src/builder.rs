//! The fluent writer (the PHP `CommentBuilder`).

use std::sync::Arc;

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::contract::CommentsApi;
use crate::data::{Meta, WriteComment};
use crate::error::CommentsError;
use crate::models::Comment;

/// A comment being put together, posted through the API it was started from
/// ([`CommentsApi::on`](crate::CommentsApi::on), the PHP `new CommentBuilder($this)`), or through
/// [`comments()`](crate::comments) when made with [`new`](Self::new) or the free
/// [`on`](crate::on), so a [`CommentsFake`](crate::CommentsFake) records it either way:
///
/// ```ignore
/// let comment = comments::on(ModelRef::of(&post)).by(ModelRef::of(&user)).body("Nice!").post().await?;
/// ```
#[derive(Clone)]
#[must_use]
pub struct CommentBuilder {
    data: WriteComment,
    api: Option<Arc<dyn CommentsApi>>,
}

impl std::fmt::Debug for CommentBuilder {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("CommentBuilder")
            .field("data", &self.data)
            .finish_non_exhaustive()
    }
}

impl CommentBuilder {
    /// A comment on `commentable`, posted through [`comments()`](crate::comments).
    pub fn new(commentable: ModelRef) -> Self {
        Self {
            data: WriteComment::new(commentable, ""),
            api: None,
        }
    }

    /// A comment on `commentable`, posted through `api`: what an implementation's
    /// [`CommentsApi::on`] returns so the builder runs against it.
    pub fn via(api: Arc<dyn CommentsApi>, commentable: ModelRef) -> Self {
        Self {
            data: WriteComment::new(commentable, ""),
            api: Some(api),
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
        match self.api {
            Some(api) => api.write(self.data).await,
            None => crate::comments().await?.write(self.data).await,
        }
    }
}
