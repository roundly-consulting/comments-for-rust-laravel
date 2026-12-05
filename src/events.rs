//! The package's events, with the PHP twin's names and fields. Each runs its listeners where it
//! is dispatched, as PHP's synchronous events do.

use laravel::event::Event;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::models::{Comment, CommentMention};

/// A comment was stored: by the API or a factory (the PHP model's `created` event).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentCreated {
    /// The comment.
    pub comment: Comment,
}

/// A comment's body was edited (also when the edit left it as it was).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentUpdated {
    /// The comment.
    pub comment: Comment,
}

/// A comment was approved.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentApproved {
    /// The comment.
    pub comment: Comment,
}

/// A comment was hidden: by a moderator, or by the reports.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentHidden {
    /// The comment.
    pub comment: Comment,
}

/// A comment was deleted (soft).
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentDeleted {
    /// The comment.
    pub comment: Comment,
}

/// The thread under a comment was locked.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentThreadLocked {
    /// The comment.
    pub comment: Comment,
}

/// The thread under a comment was unlocked.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentThreadUnlocked {
    /// The comment.
    pub comment: Comment,
}

/// A model was mentioned in an approved comment, once per person.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentMentioned {
    /// The mention, with the model it resolved to.
    pub mention: CommentMention,
}

/// Every comment of one subject moved onto another.
#[derive(Debug, Clone, Event)]
#[event(at_dispatch)]
pub struct CommentsTransferred {
    /// The subject they left.
    pub from: ModelRef,
    /// The subject they moved to.
    pub to: ModelRef,
    /// How many moved.
    pub count: u64,
}
