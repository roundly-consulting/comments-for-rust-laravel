//! The package's listeners: `CommentCreated` from the model's `Created` event (factories too, as
//! the PHP model's `$dispatchesEvents`), and the reports bridge (the PHP
//! `SyncCommentVisibilityFromReports`).

use laravel::event::Event;
use laravel::model::{Created, update};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::events::{ReportResolved, ReportThresholdReached};

use crate::config::CommentsConfig;
use crate::enums::CommentStatus;
use crate::error::CommentsError;
use crate::events::{CommentCreated, CommentHidden};
use crate::models::Comment;

/// Dispatches [`CommentCreated`] for every stored comment.
pub(crate) async fn comment_created(event: Event<Created<Comment>>) -> laravel::Result<()> {
    CommentCreated {
        comment: event.model.clone(),
    }
    .dispatch()
    .await
}

/// Hides a comment whose report was upheld (`COMMENTS_MODERATION_ON_RESOLVED=hide`).
pub(crate) async fn report_resolved(event: Event<ReportResolved>) -> laravel::Result<()> {
    if !CommentsConfig::current().on_resolved().map_err(CommentsError::from)? {
        return Ok(());
    }
    hide(event.report.reported()).await
}

/// Hides a comment that crossed the reports threshold (`COMMENTS_MODERATION_AUTO_HIDE`).
pub(crate) async fn threshold_reached(event: Event<ReportThresholdReached>) -> laravel::Result<()> {
    if !CommentsConfig::current().moderation_auto_hide {
        return Ok(());
    }
    hide(Some(event.subject.clone())).await
}

/// Hides the live, approved comment `subject` points at; anything else is left alone, so the
/// transition never re-hides a hidden comment.
async fn hide(subject: Option<ModelRef>) -> laravel::Result<()> {
    let Some(subject) = subject else {
        return Ok(());
    };
    if subject.kind != <Comment as laravel::model::Model>::META.morph {
        return Ok(());
    }
    // A comment's own key is an integer whatever `COMMENTS_KEY_TYPE` says.
    let Some(id) = subject.int_key() else {
        return Ok(());
    };
    let comment = Comment::query()
        .filter(Comment::id.eq(id) & Comment::kept())
        .first()
        .await?;
    let Some(mut comment) = comment else {
        return Ok(());
    };
    if comment.status != CommentStatus::Approved {
        return Ok(());
    }
    update!(comment {
        status: CommentStatus::Hidden
    })
    .await?;
    CommentHidden { comment }.dispatch().await
}
