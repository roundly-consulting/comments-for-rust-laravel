//! Host-model traits: one line (`impl HasComments for Post {}`, `impl GivesComments for User {}`)
//! and the model gets the PHP traits' methods. Writes go through [`comments()`](crate::comments),
//! so a [`CommentsFake`](crate::CommentsFake) records calls made here too.

use std::future::Future;

use laravel::model::Model;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey};

use crate::config::{CommentOrder, CommentsConfig};
use crate::data::WriteComment;
use crate::error::CommentsError;
use crate::models::Comment;
use crate::query::CommentQuery;

/// The subject side (the PHP `HasComments`).
pub trait HasComments: Model<Key: Into<RefKey>> + Send + Sync {
    /// Its live comments, replies included (the PHP `comments()` relation).
    fn comments(&self) -> CommentQuery {
        CommentQuery::new().for_subject(&ModelRef::of(self))
    }

    /// Its public top-level comments in the `COMMENTS_ORDER` order. With
    /// `COMMENTS_DELETED_COMMENTS=placeholder` a deleted one keeps its place.
    fn approved_comments(&self) -> CommentQuery {
        let settings = CommentsConfig::current();
        let query = public_roots(self, &settings);
        match settings.order() {
            Ok(CommentOrder::Oldest) => query.oldest(),
            _ => query.newest(),
        }
    }

    /// The public thread: public top-level comments with their public replies loaded,
    /// `COMMENTS_MAX_DEPTH - 1` levels deep. A hidden, pending or invisible comment never loads,
    /// and neither does anything below it. With `COMMENTS_DELETED_COMMENTS=placeholder` a deleted
    /// comment keeps its place at every level, with its replies.
    fn threaded_comments(&self) -> CommentQuery {
        let settings = CommentsConfig::current();
        public_roots(self, &settings).with_replies()
    }

    /// Its public comment count (the PHP `loadCommentCount()`): every live, visible and approved
    /// comment, replies included.
    fn comment_count(&self) -> impl Future<Output = Result<u64, CommentsError>> + Send {
        let query = CommentQuery::new().for_subject(&ModelRef::of(self)).visible();
        async move { query.count().await }
    }

    /// Whether new and edited comments on it are blocked by a lock.
    fn comments_locked(&self) -> impl Future<Output = Result<bool, CommentsError>> + Send {
        let me = ModelRef::of(self);
        async move { crate::comments().await?.is_locked(&me).await }
    }
}

fn public_roots<M: HasComments>(model: &M, settings: &CommentsConfig) -> CommentQuery {
    let query = CommentQuery::new()
        .for_subject(&ModelRef::of(model))
        .roots_only()
        .visible();
    if settings.placeholders() {
        query.with_deleted()
    } else {
        query
    }
}

/// The author side (the PHP `GivesComments`).
pub trait GivesComments: Model<Key: Into<RefKey>> + Send + Sync {
    /// The live comments it wrote.
    fn written_comments(&self) -> CommentQuery {
        CommentQuery::new().by_author(&ModelRef::of(self))
    }

    /// Writes a comment as this model on `commentable`.
    fn write_comment(
        &self,
        commentable: &ModelRef,
        body: &str,
        visible: bool,
    ) -> impl Future<Output = Result<Comment, CommentsError>> + Send {
        let data = WriteComment::new(commentable.clone(), body)
            .by(ModelRef::of(self))
            .visible(visible);
        async move { crate::comments().await?.write(data).await }
    }
}

impl HasComments for Comment {}
