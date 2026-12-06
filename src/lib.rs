//! # Comments for Rust Laravel
//!
//! Threaded, moderated comments on any model: replies to a configurable depth, a moderation
//! status and public visibility, a blocklist, subject and thread locks, `@mentions` with groups
//! and notify-once, edit history, soft-delete placeholders, metadata with JSON-path filters,
//! transfers between subjects, likes, reports with auto-hide, and attachments with inline
//! `[media:UUID]` rendering. The Rust twin of `comments-for-laravel`: same tables, same rules,
//! same JSON.
//!
//! - [`comments()`]: the [`CommentsApi`] as registered in the container (the facade);
//! - [`on()`], [`query()`], [`for_subject()`], [`by_author()`]: the fluent writer and the queries;
//! - [`CommentsManager`]: the contract's implementation, for dependency injection;
//! - [`CommentsFake`]: a recording double for host tests;
//! - [`actions`]: the use cases themselves.
//!
//! Host models implement the traits:
//!
//! ```no_run
//! # use laravel::model::model;
//! use comments_for_rust_laravel::{GivesComments, HasComments};
//!
//! #[model]
//! pub struct Post {
//!     pub id: i64,
//! }
//!
//! #[model]
//! pub struct User {
//!     pub id: i64,
//! }
//!
//! impl HasComments for Post {}
//! impl GivesComments for User {}
//! ```

pub mod actions;
mod builder;
mod config;
mod contract;
mod contracts;
pub mod data;
mod enums;
mod error;
pub mod events;
mod fake;
mod helper;
mod integrations;
mod listeners;
mod manager;
mod media;
mod models;
mod provider;
mod query;
mod resources;
pub mod scopes;
mod support;
pub mod testing;
mod traits;

pub use builder::CommentBuilder;
pub use config::{AttachmentVisibility, BlocklistAction, CommentOrder, CommentsConfig, DeletedComments, OnMissing};
pub use contract::CommentsApi;
pub use contracts::{CommentPolicy, MentionResolver, NoMentions};
pub use data::{Mentioned, Meta, UpdateComment, WriteComment};
pub use enums::CommentStatus;
pub use error::CommentsError;
pub use fake::{CommentsFake, Recorded, RecordedCall, RecordedTransfer};
pub use helper::{by_author, comments, for_subject, on, query};
pub use likes_for_rust_laravel::{clear_actor, set_actor};
pub use manager::CommentsManager;
pub use models::{
    Comment, CommentFactory, CommentLock, CommentLockFactory, CommentMention, CommentMentionFactory, CommentRevision,
    CommentRevisionFactory,
};
pub use provider::CommentsServiceProvider;
pub use query::{CommentNode, CommentQuery, MetaValue};
pub use resources::{AUTHOR_ROLE, CommentResource, EDITOR_ROLE, revision_resource};
pub use support::keys::{HostKey, host_key_type};
pub use support::meta_path::column as meta_column;
pub use support::tokens::extract_uuids as media_tokens;
pub use traits::{GivesComments, HasComments};

// Hosts pass host models (`ModelRef`), implement `CommentPolicy` / `MentionResolver`
// (`async_trait`) or the author/editor rendering (`RenderReference`), and read `CommentStatus` labels (`Helpers`) without adding the toolkit or the
// enums crate themselves.
pub use enums_for_rust_laravel::Helpers;
pub use package_toolkit_for_rust_laravel::async_trait;
pub use package_toolkit_for_rust_laravel::reference::{ModelRef, RefKey, RenderReference};

/// The translation namespace (`comments::comments.…`).
pub const NAMESPACE: &str = "comments";
