//! A recording test double for the API (the PHP `Comments::fake()`).

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::builder::CommentBuilder;
use crate::contract::CommentsApi;
use crate::data::WriteComment;
use crate::error::CommentsError;
use crate::manager::CommentsManager;
use crate::models::{Comment, CommentLock, CommentRevision};
use crate::query::CommentQuery;

/// What a recorded call did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Recorded {
    /// A comment was posted.
    Posted,
    /// A comment was edited.
    Updated,
    /// A comment was deleted (soft).
    Deleted,
    /// A comment was restored.
    Restored,
    /// A comment was approved.
    Approved,
    /// A comment was hidden.
    Hidden,
    /// A subject was locked.
    Locked,
    /// A subject was unlocked.
    Unlocked,
    /// A thread was locked.
    ThreadLocked,
    /// A thread was unlocked.
    ThreadUnlocked,
}

/// One recorded call: the comment it acted on, or the subject it locked or unlocked.
#[derive(Debug, Clone)]
pub enum RecordedCall {
    /// A comment call.
    Comment(Box<Comment>),
    /// A subject lock call.
    Subject(ModelRef),
}

/// One recorded transfer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedTransfer {
    /// The subject the comments left.
    pub from: ModelRef,
    /// The subject they moved to.
    pub to: ModelRef,
    /// How many moved.
    pub count: u64,
}

/// The package's API for host tests: every call still runs (a Rust fake can't build models, so
/// it forwards to the manager, as the PHP fake calls its parent) and is recorded once it
/// succeeds, for the `assert_*` helpers.
///
/// ```no_run
/// # use std::sync::Arc;
/// # use laravel::testing::prelude::*;
/// # use comments_for_rust_laravel::{CommentsApi, CommentsFake, Recorded};
/// # fn test(app: Application) {
/// let fake = Arc::new(CommentsFake::new());
/// app.swap_as(fake.clone() as Arc<dyn CommentsApi>);
/// // … run the code under test …
/// fake.assert_comment_matching(Recorded::Posted, |comment| comment.comment == "Nice!");
/// # }
/// ```
///
/// A builder or query started from the fake ([`on`](CommentsApi::on),
/// [`query`](CommentsApi::query), …) runs through it, swapped in or not. A clone shares the
/// recordings.
#[derive(Debug, Default, Clone)]
pub struct CommentsFake {
    manager: CommentsManager,
    records: Arc<Mutex<BTreeMap<Recorded, Vec<RecordedCall>>>>,
    transfers: Arc<Mutex<Vec<RecordedTransfer>>>,
}

impl CommentsFake {
    /// An empty fake.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    fn record(&self, kind: Recorded, call: RecordedCall) {
        if let Ok(mut records) = self.records.lock() {
            records.entry(kind).or_default().push(call);
        }
    }

    fn comment(&self, kind: Recorded, comment: Comment) -> Comment {
        self.record(kind, RecordedCall::Comment(Box::new(comment.clone())));
        comment
    }

    /// The recorded calls of `kind`, in order.
    pub fn recorded(&self, kind: Recorded) -> Vec<RecordedCall> {
        self.records
            .lock()
            .map_or_default(|records| records.get(&kind).cloned().unwrap_or_default())
    }

    /// The recorded transfers, in order.
    pub fn transfers(&self) -> Vec<RecordedTransfer> {
        self.transfers.lock().map_or_default(|transfers| transfers.clone())
    }

    /// Asserts at least one call of `kind` was recorded (the PHP `assertPosted()`, …).
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_recorded(&self, kind: Recorded) {
        assert!(
            !self.recorded(kind).is_empty(),
            "Expected a {kind:?} comment call, but none was."
        );
    }

    /// Asserts no call of `kind` was recorded (the PHP `assertNothingPosted()`, …).
    ///
    /// # Panics
    ///
    /// When one was.
    #[track_caller]
    pub fn assert_nothing_recorded(&self, kind: Recorded) {
        let count = self.recorded(kind).len();
        assert_eq!(count, 0, "Expected no {kind:?} comment call, but {count} were.");
    }

    /// Asserts a call of `kind` on `comment` (by key) was recorded.
    ///
    /// # Panics
    ///
    /// When none was.
    #[track_caller]
    pub fn assert_comment(&self, kind: Recorded, comment: &Comment) {
        let id = comment.id;
        assert!(
            self.recorded(kind)
                .iter()
                .any(|call| matches!(call, RecordedCall::Comment(recorded) if recorded.id == id)),
            "Expected a {kind:?} comment call matching the given comment, but none did."
        );
    }

    /// Asserts a call of `kind` whose comment matches `check` was recorded.
    ///
    /// # Panics
    ///
    /// When none matches.
    #[track_caller]
    pub fn assert_comment_matching(&self, kind: Recorded, check: impl Fn(&Comment) -> bool) {
        assert!(
            self.recorded(kind)
                .iter()
                .any(|call| matches!(call, RecordedCall::Comment(recorded) if check(recorded))),
            "Expected a {kind:?} comment call matching the callback, but none did."
        );
    }

    /// Asserts `subject` was locked ([`Recorded::Locked`]) or unlocked ([`Recorded::Unlocked`]).
    ///
    /// # Panics
    ///
    /// When it wasn't.
    #[track_caller]
    pub fn assert_subject(&self, kind: Recorded, subject: &ModelRef) {
        assert!(
            self.recorded(kind)
                .iter()
                .any(|call| matches!(call, RecordedCall::Subject(recorded) if same(recorded, subject))),
            "Expected a {kind:?} comment call matching the given subject, but none did."
        );
    }

    /// Asserts comments were transferred.
    ///
    /// # Panics
    ///
    /// When none were.
    #[track_caller]
    pub fn assert_transferred(&self) {
        assert!(
            !self.transfers().is_empty(),
            "Expected comments to be transferred, but none were."
        );
    }

    /// Asserts comments were transferred from `from` and/or to `to` (`None`: any).
    ///
    /// # Panics
    ///
    /// When no transfer matches.
    #[track_caller]
    pub fn assert_transferred_between(&self, from: Option<&ModelRef>, to: Option<&ModelRef>) {
        assert!(
            self.transfers()
                .iter()
                .any(|transfer| from.is_none_or(|from| same(&transfer.from, from))
                    && to.is_none_or(|to| same(&transfer.to, to))),
            "Expected comments to be transferred matching the given subjects, but none did."
        );
    }

    /// Asserts a transfer matching `check` (from, to, count) was recorded.
    ///
    /// # Panics
    ///
    /// When none matches.
    #[track_caller]
    pub fn assert_transferred_matching(&self, check: impl Fn(&ModelRef, &ModelRef, u64) -> bool) {
        assert!(
            self.transfers()
                .iter()
                .any(|transfer| check(&transfer.from, &transfer.to, transfer.count)),
            "Expected comments to be transferred matching the callback, but none did."
        );
    }

    /// Asserts no comments were transferred.
    ///
    /// # Panics
    ///
    /// When some were.
    #[track_caller]
    pub fn assert_nothing_transferred(&self) {
        let count = self.transfers().len();
        assert_eq!(count, 0, "Expected no comments to be transferred, but {count} were.");
    }
}

fn same(left: &ModelRef, right: &ModelRef) -> bool {
    left.kind == right.kind && crate::support::keys::key_of(left).ok() == crate::support::keys::key_of(right).ok()
}

#[async_trait]
impl CommentsApi for CommentsFake {
    async fn write(&self, comment: WriteComment) -> Result<Comment, CommentsError> {
        let comment = self.manager.write(comment).await?;
        Ok(self.comment(Recorded::Posted, comment))
    }

    async fn update(&self, comment: &Comment, body: &str, editor: Option<ModelRef>) -> Result<Comment, CommentsError> {
        let comment = self.manager.update(comment, body, editor).await?;
        Ok(self.comment(Recorded::Updated, comment))
    }

    async fn history(&self, comment: &Comment) -> Result<Vec<CommentRevision>, CommentsError> {
        self.manager.history(comment).await
    }

    async fn delete(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        let comment = self.manager.delete(comment).await?;
        Ok(self.comment(Recorded::Deleted, comment))
    }

    async fn restore(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        let comment = self.manager.restore(comment).await?;
        Ok(self.comment(Recorded::Restored, comment))
    }

    async fn approve(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        let comment = self.manager.approve(comment).await?;
        Ok(self.comment(Recorded::Approved, comment))
    }

    async fn hide(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        let comment = self.manager.hide(comment).await?;
        Ok(self.comment(Recorded::Hidden, comment))
    }

    async fn lock(&self, subject: &ModelRef) -> Result<CommentLock, CommentsError> {
        let lock = self.manager.lock(subject).await?;
        self.record(Recorded::Locked, RecordedCall::Subject(subject.clone()));
        Ok(lock)
    }

    async fn unlock(&self, subject: &ModelRef) -> Result<(), CommentsError> {
        self.manager.unlock(subject).await?;
        self.record(Recorded::Unlocked, RecordedCall::Subject(subject.clone()));
        Ok(())
    }

    async fn is_locked(&self, subject: &ModelRef) -> Result<bool, CommentsError> {
        self.manager.is_locked(subject).await
    }

    async fn lock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        let comment = self.manager.lock_thread(comment).await?;
        Ok(self.comment(Recorded::ThreadLocked, comment))
    }

    async fn unlock_thread(&self, comment: &Comment) -> Result<Comment, CommentsError> {
        let comment = self.manager.unlock_thread(comment).await?;
        Ok(self.comment(Recorded::ThreadUnlocked, comment))
    }

    async fn is_thread_locked(&self, comment: &Comment) -> Result<bool, CommentsError> {
        self.manager.is_thread_locked(comment).await
    }

    async fn blocklisted(&self, body: &str) -> Result<bool, CommentsError> {
        self.manager.blocklisted(body).await
    }

    async fn transfer(&self, from: &ModelRef, to: &ModelRef) -> Result<u64, CommentsError> {
        let count = self.manager.transfer(from, to).await?;
        if let Ok(mut transfers) = self.transfers.lock() {
            transfers.push(RecordedTransfer {
                from: from.clone(),
                to: to.clone(),
                count,
            });
        }
        Ok(count)
    }

    fn on(&self, commentable: ModelRef) -> CommentBuilder {
        CommentBuilder::via(Arc::new(self.clone()), commentable)
    }

    fn query(&self) -> CommentQuery {
        CommentQuery::via(Arc::new(self.clone()))
    }

    fn for_subject(&self, subject: &ModelRef) -> CommentQuery {
        self.query().for_subject(subject)
    }

    fn by_author(&self, author: &ModelRef) -> CommentQuery {
        self.query().by_author(author)
    }
}
