//! Input and output structs: the PHP twin's DTOs.

use std::fmt;

use laravel::db;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde::de::{self, Deserializer, MapAccess, SeqAccess, Visitor};
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::models::Comment;

/// A comment's free-form `meta` column: a JSON object, stored as written (key order kept on
/// SQLite; PostgreSQL's `jsonb` orders keys its own way). Empty, it is stored as `[]`, PHP's empty
/// array.
#[derive(Debug, Clone, PartialEq, Default, db::Json)]
pub struct Meta(pub Map<String, Value>);

impl Meta {
    /// Meta from key/value pairs.
    pub fn from_pairs<K: Into<String>, V: Into<Value>>(pairs: impl IntoIterator<Item = (K, V)>) -> Self {
        Self(
            pairs
                .into_iter()
                .map(|(key, value)| (key.into(), value.into()))
                .collect(),
        )
    }

    /// Meta from a JSON value: an object's entries; anything else is empty.
    #[must_use]
    pub fn from_value(value: Value) -> Self {
        match value {
            Value::Object(map) => Self(map),
            _ => Self::default(),
        }
    }

    /// The value at the dot-notation `path` (`tickets.role`), as PHP's `data_get` reads it.
    #[must_use]
    pub fn get(&self, path: &str) -> Option<&Value> {
        let mut segments = path.split('.');
        let mut current = self.0.get(segments.next()?)?;
        for segment in segments {
            current = match current {
                Value::Object(map) => map.get(segment)?,
                // Only the canonical spelling is a list index: PHP's `"01"` or `"+1"` is a
                // string key no list has.
                Value::Array(items) => {
                    let index = segment.parse::<usize>().ok()?;
                    if index.to_string() != segment {
                        return None;
                    }
                    items.get(index)?
                }
                _ => return None,
            };
        }
        Some(current)
    }

    /// Whether the dot-notation `path` is present (a key holding `null` counts), as PHP's
    /// `Arr::has` reads it.
    #[must_use]
    pub fn has(&self, path: &str) -> bool {
        self.get(path).is_some()
    }

    /// Whether it is empty.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// `other`'s top-level keys over these (PHP's `array_replace`).
    pub fn merge(&mut self, other: Self) {
        for (key, value) in other.0 {
            self.0.insert(key, value);
        }
    }
}

impl Serialize for Meta {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if self.0.is_empty() {
            return serializer
                .serialize_seq(Some(0))
                .and_then(serde::ser::SerializeSeq::end);
        }
        let mut map = serializer.serialize_map(Some(self.0.len()))?;
        for (key, value) in &self.0 {
            map.serialize_entry(key, value)?;
        }
        map.end()
    }
}

impl<'de> Deserialize<'de> for Meta {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct MetaVisitor;

        impl<'de> Visitor<'de> for MetaVisitor {
            type Value = Meta;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a JSON object or array")
            }

            fn visit_map<A: MapAccess<'de>>(self, mut access: A) -> Result<Meta, A::Error> {
                let mut map = Map::new();
                while let Some((key, value)) = access.next_entry::<String, Value>()? {
                    map.insert(key, value);
                }
                Ok(Meta(map))
            }

            // A PHP list (or the empty array) keys its items by position.
            fn visit_seq<A: SeqAccess<'de>>(self, mut access: A) -> Result<Meta, A::Error> {
                let mut map = Map::new();
                let mut index = 0_usize;
                while let Some(value) = access.next_element::<Value>()? {
                    map.insert(index.to_string(), value);
                    index += 1;
                }
                Ok(Meta(map))
            }

            fn visit_unit<E: de::Error>(self) -> Result<Meta, E> {
                Ok(Meta::default())
            }
        }

        deserializer.deserialize_any(MetaVisitor)
    }
}

/// A new comment (the PHP `WriteCommentData`).
#[derive(Debug, Clone)]
pub struct WriteComment {
    /// What it is about.
    pub commentable: ModelRef,
    /// The text; trimmed before it is checked and stored.
    pub body: String,
    /// Who wrote it (`None`: a guest).
    pub author: Option<ModelRef>,
    /// Shown to the public once approved.
    pub visible: bool,
    /// The comment it replies to.
    pub parent: Option<Comment>,
    /// Free-form metadata.
    pub meta: Meta,
}

impl WriteComment {
    /// A visible top-level comment by a guest on `commentable`.
    pub fn new(commentable: ModelRef, body: impl Into<String>) -> Self {
        Self {
            commentable,
            body: body.into(),
            author: None,
            visible: true,
            parent: None,
            meta: Meta::default(),
        }
    }

    /// Written by `author`.
    #[must_use]
    pub fn by(mut self, author: ModelRef) -> Self {
        self.author = Some(author);
        self
    }

    /// Shown to the public (or not) once approved.
    #[must_use]
    pub fn visible(mut self, visible: bool) -> Self {
        self.visible = visible;
        self
    }

    /// A reply to `parent`.
    #[must_use]
    pub fn reply(mut self, parent: Comment) -> Self {
        self.parent = Some(parent);
        self
    }

    /// With `meta` merged over the metadata so far (top-level keys replaced).
    #[must_use]
    pub fn meta(mut self, meta: Meta) -> Self {
        self.meta.merge(meta);
        self
    }
}

/// An edit (the PHP `UpdateCommentData`).
#[derive(Debug, Clone)]
pub struct UpdateComment {
    /// The comment edited.
    pub comment: Comment,
    /// The new text; trimmed before it is checked and stored.
    pub body: String,
    /// Who edited it, named in the revision with `COMMENTS_EDIT_HISTORY` on.
    pub editor: Option<ModelRef>,
}

impl UpdateComment {
    /// `comment` edited to `body`.
    pub fn new(comment: Comment, body: impl Into<String>) -> Self {
        Self {
            comment,
            body: body.into(),
            editor: None,
        }
    }

    /// Edited by `editor`.
    #[must_use]
    pub fn by(mut self, editor: ModelRef) -> Self {
        self.editor = Some(editor);
        self
    }
}

/// Who a `@handle` mentions (the PHP resolver's answer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Mentioned {
    /// Nobody: the raw handle is stored, linked to no one.
    Nobody,
    /// One model.
    Model(ModelRef),
    /// A group (the PHP `MentionableGroup`): each member is stored once, without the comment's
    /// own author, and notified once.
    Group(Vec<ModelRef>),
}
