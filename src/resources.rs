//! The JSON shapes (the PHP `CommentResource`, `CommentRevisionResource` and `CommentCollection`).
//!
//! No class name goes over the wire: the author and the editors render through the toolkit's
//! [`RenderReference`](package_toolkit_for_rust_laravel::reference::RenderReference) under the
//! roles [`AUTHOR_ROLE`] and [`EDITOR_ROLE`], `{id, type}` with the morph name by default. Bind
//! your own renderer to add a name, an avatar or anything else your API needs.

use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::{self, ModelRef};
use serde_json::{Map, Value, json};

use crate::error::CommentsError;
use crate::models::CommentRevision;
use crate::query::CommentNode;

/// The role a comment's author renders under.
pub const AUTHOR_ROLE: &str = "comments.author";

/// The role a revision's editor renders under.
pub const EDITOR_ROLE: &str = "comments.editor";

/// Carbon's `toIso8601String()` in UTC: `2026-01-02T03:04:05+00:00`.
fn iso(moment: Option<Timestamp>) -> Value {
    moment.map_or(Value::Null, |moment| {
        Value::String(moment.strftime("%Y-%m-%dT%H:%M:%S+00:00").to_string())
    })
}

async fn render(role: &str, reference: Option<ModelRef>) -> Result<Value, CommentsError> {
    match reference {
        Some(reference) => Ok(reference::render_one(role, &reference).await?),
        None => Ok(Value::Null),
    }
}

/// A revision's JSON: `{revision, body, editor?, edited_at}`; `editor` only when asked for
/// (`null` for an unknown editor).
///
/// # Errors
///
/// The host renderer's error.
pub async fn revision_resource(revision: &CommentRevision, with_editor: bool) -> Result<Value, CommentsError> {
    let mut map = Map::new();
    map.insert("revision".to_owned(), json!(revision.revision));
    map.insert("body".to_owned(), json!(revision.body));
    if with_editor {
        map.insert("editor".to_owned(), render(EDITOR_ROLE, revision.editor()).await?);
    }
    map.insert("edited_at".to_owned(), iso(revision.created_at));
    Ok(Value::Object(map))
}

/// Renders comments the way the PHP `CommentResource` does, with the parts the caller asks for
/// (the PHP resource renders a part when its relation is loaded):
///
/// `{id, body, status, visible, parent_id, locked, deleted?, author?, likes?, attachments?,
/// history?, replies?, created_at, updated_at}`
///
/// `deleted` shows with `COMMENTS_DELETED_COMMENTS=placeholder`, and a placeholder renders only
/// its structure: no body, a `null` author, no likes, attachments or history. `replies` shows
/// where the node's replies were loaded.
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct CommentResource {
    author: bool,
    // Outer: asked for; inner: the viewer (`None`: the acting model).
    #[allow(clippy::option_option)]
    likes: Option<Option<ModelRef>>,
    attachments: bool,
    history: Option<bool>,
}

impl CommentResource {
    /// The bare shape.
    pub fn new() -> Self {
        Self::default()
    }

    /// With the author (the PHP `actor` relation loaded).
    pub fn with_author(mut self) -> Self {
        self.author = true;
        self
    }

    /// With the like payload `{count, viewer_state, breakdown}` for `viewer` (`None`: the acting
    /// model, a guest when there is none).
    pub fn with_likes(mut self, viewer: Option<ModelRef>) -> Self {
        self.likes = Some(viewer);
        self
    }

    /// With the attachments `[{id, url}]`, each URL signed for a private attachment.
    pub fn with_attachments(mut self) -> Self {
        self.attachments = true;
        self
    }

    /// With the edit history, oldest edit first; `editors` adds each revision's editor (the PHP
    /// `revisions.editor` relation loaded).
    pub fn with_history(mut self, editors: bool) -> Self {
        self.history = Some(editors);
        self
    }

    /// One comment's JSON.
    ///
    /// # Errors
    ///
    /// A database, likes, media or host renderer error.
    pub async fn render(&self, node: &CommentNode) -> Result<Value, CommentsError> {
        let placeholder = node.is_placeholder();
        let placeholders = crate::config::CommentsConfig::current().placeholders();
        let mut map = Map::new();
        map.insert("id".to_owned(), json!(node.id));
        map.insert(
            "body".to_owned(),
            if placeholder {
                Value::Null
            } else {
                json!(node.comment.comment)
            },
        );
        map.insert("status".to_owned(), json!(node.status.as_str()));
        map.insert("visible".to_owned(), json!(node.visible));
        map.insert("parent_id".to_owned(), json!(node.parent_id));
        map.insert("locked".to_owned(), json!(node.is_locked()));
        if placeholders {
            map.insert("deleted".to_owned(), json!(node.trashed()));
        }
        if self.author {
            let author = if placeholder {
                Value::Null
            } else {
                render(AUTHOR_ROLE, node.actor()).await?
            };
            map.insert("author".to_owned(), author);
        }
        if !placeholder {
            if let Some(viewer) = &self.likes {
                let likes = node.like_state(viewer.clone()).await?;
                map.insert("likes".to_owned(), likes.to_json());
            }
            if self.attachments {
                let mut attachments = Vec::new();
                for media in node.attachments().await? {
                    attachments.push(json!({
                        "id": media.uuid.to_string(),
                        "url": node.resolve_attachment_url(&media, "").await?,
                    }));
                }
                map.insert("attachments".to_owned(), Value::Array(attachments));
            }
            if let Some(editors) = self.history {
                let mut history = Vec::new();
                for revision in node.revisions().await? {
                    history.push(revision_resource(&revision, editors).await?);
                }
                map.insert("history".to_owned(), Value::Array(history));
            }
        }
        if let Some(replies) = &node.replies {
            map.insert(
                "replies".to_owned(),
                Value::Array(Box::pin(self.collection(replies)).await?),
            );
        }
        map.insert("created_at".to_owned(), iso(node.created_at));
        map.insert("updated_at".to_owned(), iso(node.updated_at));
        Ok(Value::Object(map))
    }

    /// Several comments' JSON, in order (the PHP `CommentCollection`).
    ///
    /// # Errors
    ///
    /// See [`render`](Self::render).
    pub async fn collection(&self, nodes: &[CommentNode]) -> Result<Vec<Value>, CommentsError> {
        let mut rendered = Vec::with_capacity(nodes.len());
        for node in nodes {
            rendered.push(self.render(node).await?);
        }
        Ok(rendered)
    }
}
