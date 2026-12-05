//! Database assertions for host tests (the PHP `AssertsComments` trait). Deleted comments don't
//! count, as the PHP `SoftDeletes` scope leaves them out.

use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::models::Comment;

async fn count(subject: &ModelRef, body: Option<&str>) -> u64 {
    let condition = match Comment::on(subject) {
        Ok(condition) => condition,
        Err(error) => panic!("{error}"),
    };
    let mut query = Comment::query().filter(condition & Comment::kept());
    if let Some(body) = body {
        query = query.filter(Comment::comment.eq(body));
    }
    match query.count().await {
        Ok(count) => count,
        Err(error) => panic!("the comments query failed: {error}"),
    }
}

/// Asserts `subject` has a live comment (with exactly `body`, when given).
///
/// # Panics
///
/// When it hasn't, or the query fails.
pub async fn assert_commented(subject: &ModelRef, body: Option<&str>) {
    let suffix = body.map_or_else(String::new, |body| format!(" with body [{body}]"));
    assert!(
        count(subject, body).await > 0,
        "Failed asserting that the subject has a comment{suffix}."
    );
}

/// Asserts `subject` has no live comment.
///
/// # Panics
///
/// When it has, or the query fails.
pub async fn assert_not_commented(subject: &ModelRef) {
    assert!(
        count(subject, None).await == 0,
        "Failed asserting that the subject has no comments."
    );
}

/// Asserts `subject` has `expected` live comments.
///
/// # Panics
///
/// When the count differs, or the query fails.
pub async fn assert_comment_count(subject: &ModelRef, expected: u64) {
    let actual = count(subject, None).await;
    assert_eq!(
        actual, expected,
        "Failed asserting that the subject has {expected} comment(s); found {actual}."
    );
}
