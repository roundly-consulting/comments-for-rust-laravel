//! The facade stand-in: [`comments()`] resolves the [`CommentsApi`] from the container, so a test
//! that swaps in a [`CommentsFake`](crate::CommentsFake) sees every call; the free functions start
//! the fluent writer and the queries.

use laravel::container::Inject;
use package_toolkit_for_rust_laravel::reference::ModelRef;

use crate::builder::CommentBuilder;
use crate::contract::CommentsApi;
use crate::query::CommentQuery;

/// The package's API, as registered in the container: the manager, or a fake in tests.
///
/// # Errors
///
/// Outside an application, or when the provider isn't registered.
pub async fn comments() -> laravel::Result<Inject<dyn CommentsApi>> {
    package_toolkit_for_rust_laravel::app::resolve::<dyn CommentsApi>().await
}

/// A fluent comment on `commentable` (the PHP `Comments::on()`).
pub fn on(commentable: ModelRef) -> CommentBuilder {
    CommentBuilder::new(commentable)
}

/// A site-wide read and moderation query (the PHP `Comments::query()`).
pub fn query() -> CommentQuery {
    CommentQuery::new()
}

/// A query on `subject`'s comments (the PHP `Comments::for()`).
pub fn for_subject(subject: &ModelRef) -> CommentQuery {
    CommentQuery::new().for_subject(subject)
}

/// A query on `author`'s comments (the PHP `Comments::byAuthor()`).
pub fn by_author(author: &ModelRef) -> CommentQuery {
    CommentQuery::new().by_author(author)
}
