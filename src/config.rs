//! The package settings (`COMMENTS_*`), with the PHP twin's strict readers.

// One flag per PHP setting: the twin's config keys, not a state machine.
#![allow(clippy::struct_excessive_bools)]

use std::future::Future;

use laravel::config::Section;
use laravel::context::Context;
use package_toolkit_for_rust_laravel::config::{ConfigError, ensure_one_of};

use crate::enums::CommentStatus;
use crate::support::blocklist::Blocklist;

tokio::task_local! {
    static SCOPED: CommentsConfig;
}

/// The package's settings, read from the environment (the PHP twin's `config/comments.php`).
///
/// Settings the PHP twin keeps in the config file without an env variable read `COMMENTS_<KEY>`
/// here (`COMMENTS_BLOCKLIST`, `COMMENTS_MODERATION_AUTO_HIDE`, `COMMENTS_MEDIA_INLINE_ENABLED`,
/// …); hosts may also change them in code with `config.section_mut::<CommentsConfig>()`, or for
/// one piece of work with [`CommentsConfig::scope`]. A blank value is not set, so the default
/// applies. Every value is checked when the application boots, so a typo stops it instead of
/// quietly picking a side.
#[derive(Clone, Debug, Section)]
pub struct CommentsConfig {
    /// Run the package migrations (`COMMENTS_RUN_MIGRATIONS`); off when the host copies them.
    #[env("COMMENTS_RUN_MIGRATIONS", default = true)]
    pub run_migrations: bool,

    /// The key type of the actor, commentable, mentionable, lockable and editor columns
    /// (`COMMENTS_KEY_TYPE`): `bigint`, `uuid` or `ulid`. It must be the type this build stores
    /// ([`host_key_type`](crate::host_key_type)): `uuid` and `ulid` need the `uuid-keys` /
    /// `ulid-keys` feature.
    #[env("COMMENTS_KEY_TYPE", default = "bigint")]
    pub key_type: String,

    /// New comments start `pending` (`COMMENTS_REQUIRE_APPROVAL`).
    #[env("COMMENTS_REQUIRE_APPROVAL", default = false)]
    pub require_approval: bool,

    /// The longest body, in characters (`COMMENTS_MAX_LENGTH`, at least 1).
    #[env("COMMENTS_MAX_LENGTH", default = "5000")]
    pub max_length: String,

    /// The deepest reply level; a root is level 1 (`COMMENTS_MAX_DEPTH`, at least 1).
    #[env("COMMENTS_MAX_DEPTH", default = "5")]
    pub max_depth: String,

    /// `latest` (newest first) or `oldest` (`COMMENTS_ORDER`).
    #[env("COMMENTS_ORDER", default = "latest")]
    pub order: String,

    /// The banned words and `/patterns/flags` (`COMMENTS_BLOCKLIST`): a JSON array of strings,
    /// so an entry may hold a comma.
    #[env("COMMENTS_BLOCKLIST", default = "")]
    pub blocklist: String,

    /// `reject`, `pending` or `hidden` (`COMMENTS_BLOCKLIST_ACTION`).
    #[env("COMMENTS_BLOCKLIST_ACTION", default = "reject")]
    pub blocklist_action: String,

    /// Keep the replaced body of every edit (`COMMENTS_EDIT_HISTORY`).
    #[env("COMMENTS_EDIT_HISTORY", default = false)]
    pub edit_history: bool,

    /// `remove` or `placeholder` (`COMMENTS_DELETED_COMMENTS`).
    #[env("COMMENTS_DELETED_COMMENTS", default = "remove")]
    pub deleted_comments: String,

    /// Ask the bound [`CommentPolicy`](crate::CommentPolicy) before every write
    /// (`COMMENTS_AUTHORIZATION`).
    #[env("COMMENTS_AUTHORIZATION", default = false)]
    pub authorization: bool,

    /// `hide` a comment whose report is upheld; `off` turns it off (`COMMENTS_MODERATION_ON_RESOLVED`).
    /// PHP's `null` lives in its config file only, and a blank or `null` environment value reads
    /// the default here, so `off` (or `false`) spells it; a blank value set in code also turns it
    /// off.
    #[env("COMMENTS_MODERATION_ON_RESOLVED", default = "hide")]
    pub moderation_on_resolved: String,

    /// Hide a comment that crosses the reports threshold (`COMMENTS_MODERATION_AUTO_HIDE`).
    #[env("COMMENTS_MODERATION_AUTO_HIDE", default = true)]
    pub moderation_auto_hide: bool,

    /// The media bucket attachments go to (`COMMENTS_MEDIA_ATTACHMENTS_BUCKET`).
    #[env("COMMENTS_MEDIA_ATTACHMENTS_BUCKET", default = "attachments")]
    pub media_attachments_bucket: String,

    /// `private` or `public` (`COMMENTS_MEDIA_VISIBILITY`).
    #[env("COMMENTS_MEDIA_VISIBILITY", default = "private")]
    pub media_visibility: String,

    /// The disk every attachment goes to (`COMMENTS_MEDIA_DISK`); blank: by visibility.
    #[env("COMMENTS_MEDIA_DISK", default = "")]
    pub media_disk: String,

    /// The disk private attachments (and their variants) go to when no disk is set
    /// (`COMMENTS_MEDIA_PRIVATE_DISK`).
    #[env("COMMENTS_MEDIA_PRIVATE_DISK", default = "local")]
    pub media_private_disk: String,

    /// The accepted mime types (`COMMENTS_MEDIA_ACCEPTED_MIME_TYPES`, a comma list; empty: any).
    #[env("COMMENTS_MEDIA_ACCEPTED_MIME_TYPES", separator = ",", default = Vec::new())]
    pub media_accepted_mime_types: Vec<String>,

    /// The largest attachment in bytes (`COMMENTS_MEDIA_MAX_FILE_SIZE`); blank: the media
    /// library's own limit.
    #[env("COMMENTS_MEDIA_MAX_FILE_SIZE", default = "")]
    pub media_max_file_size: String,

    /// The responsive widths (`COMMENTS_MEDIA_RESPONSIVE_WIDTHS`, a comma list); blank: the media
    /// library's ladder.
    #[env("COMMENTS_MEDIA_RESPONSIVE_WIDTHS", separator = ",", default = Vec::new())]
    pub media_responsive_widths: Vec<String>,

    /// Minutes a signed attachment URL lives (`COMMENTS_MEDIA_TEMPORARY_URL_LIFETIME`); blank: the
    /// media library's default.
    #[env("COMMENTS_MEDIA_TEMPORARY_URL_LIFETIME", default = "")]
    pub media_temporary_url_lifetime: String,

    /// Render `[media:UUID]` tokens (`COMMENTS_MEDIA_INLINE_ENABLED`).
    #[env("COMMENTS_MEDIA_INLINE_ENABLED", default = true)]
    pub media_inline_enabled: bool,

    /// The variant a token renders by default (`COMMENTS_MEDIA_INLINE_DEFAULT_VARIANT`; blank:
    /// the original).
    #[env("COMMENTS_MEDIA_INLINE_DEFAULT_VARIANT", default = "")]
    pub media_inline_default_variant: String,

    /// `strip` or `keep` a token whose media is missing (`COMMENTS_MEDIA_INLINE_ON_MISSING`).
    #[env("COMMENTS_MEDIA_INLINE_ON_MISSING", default = "strip")]
    pub media_inline_on_missing: String,
}

/// The default order of the reading helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommentOrder {
    /// Newest first.
    Latest,
    /// Oldest first.
    Oldest,
}

/// What a soft-deleted comment does to the public thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeletedComments {
    /// It drops out, with its replies.
    Remove,
    /// It keeps its place, rendered without its content.
    Placeholder,
}

/// What a blocklisted body does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlocklistAction {
    /// Refused.
    Reject,
    /// Stored `pending`.
    Pending,
    /// Stored `hidden`.
    Hidden,
}

impl BlocklistAction {
    /// The status a blocklisted body is held at; `None` for [`BlocklistAction::Reject`].
    #[must_use]
    pub const fn held_status(self) -> Option<CommentStatus> {
        match self {
            Self::Reject => None,
            Self::Pending => Some(CommentStatus::Pending),
            Self::Hidden => Some(CommentStatus::Hidden),
        }
    }
}

/// The attachments' visibility.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttachmentVisibility {
    /// Signed URLs only, on the private disk unless a disk is set.
    Private,
    /// Plain (CDN-rewritable) URLs.
    Public,
}

/// What an inline token whose media is missing renders as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OnMissing {
    /// Nothing.
    Strip,
    /// The token itself.
    Keep,
}

fn blank(value: &str) -> bool {
    value.trim().is_empty()
}

fn or<'a>(value: &'a str, default: &'a str) -> &'a str {
    if blank(value) { default } else { value.trim() }
}

/// A whole number of at least `min`, or `None`.
fn whole(value: &str, min: i64) -> Option<i64> {
    let value = value.trim();
    if value.is_empty()
        || !value
            .bytes()
            .enumerate()
            .all(|(at, byte)| byte.is_ascii_digit() || (at == 0 && (byte == b'-' || byte == b'+')))
    {
        return None;
    }
    value.parse::<i64>().ok().filter(|number| *number >= min)
}

fn integer(key: &str, value: &str, default: i64, min: i64) -> Result<i64, ConfigError> {
    if blank(value) {
        return Ok(default);
    }
    whole(value, min).ok_or_else(|| ConfigError::invalid(key, value, format!("expected an integer of at least {min}")))
}

impl CommentsConfig {
    /// The settings in force: the [`scope`](Self::scope)d ones, else the running
    /// application's, else the defaults (a unit test, a raw Tokio task), never a panic.
    #[must_use]
    pub fn current() -> Self {
        if let Ok(scoped) = SCOPED.try_with(Clone::clone) {
            return scoped;
        }
        Context::current()
            .and_then(|_| laravel::config().get::<Self>().cloned())
            .unwrap_or_default()
    }

    /// Runs `work` with `self` as the settings, as PHP's `config()->set('comments.…')` does for
    /// the rest of a request. Only `work` (and what it awaits in place) sees them: a queued job
    /// or a spawned task reads the application's settings.
    pub async fn scope<F: Future>(self, work: F) -> F::Output {
        SCOPED.scope(self, work).await
    }

    /// Checks every setting, as the PHP twin's strict readers do one by one.
    ///
    /// # Errors
    ///
    /// The first problem: a key type other than the one this build stores, a junk length or depth, an unknown
    /// order, action, mode, visibility or strategy, a blocklist that isn't a list of non-empty
    /// strings (or holds a pattern the regex engine can't compile), a junk size, width or
    /// lifetime, or a blank mime type.
    pub fn validate(&self) -> Result<(), ConfigError> {
        let key_type = or(&self.key_type, "bigint").to_ascii_lowercase();
        ensure_one_of("comments.key_type", &key_type, &["bigint", "uuid", "ulid"])?;
        if key_type != crate::support::keys::host_key_type() {
            return Err(ConfigError::invalid(
                "comments.key_type",
                &self.key_type,
                format!(
                    "expected {}, the type this build stores (enable the `uuid-keys` or `ulid-keys` feature for another)",
                    crate::support::keys::host_key_type()
                ),
            ));
        }
        self.max_length()?;
        self.max_depth()?;
        self.order()?;
        Blocklist::compile(&self.blocklist()?)?;
        self.blocklist_action()?;
        self.deleted_comments()?;
        self.on_resolved()?;
        self.attachments_visibility()?;
        self.accepted_mime_types()?;
        self.max_file_size()?;
        self.responsive_widths()?;
        self.temporary_url_lifetime()?;
        self.inline_on_missing()?;
        Ok(())
    }

    /// The longest body, in characters.
    ///
    /// # Errors
    ///
    /// A value that isn't an integer of at least 1.
    pub fn max_length(&self) -> Result<usize, ConfigError> {
        let length = integer("comments.max_length", &self.max_length, 5000, 1)?;
        Ok(usize::try_from(length).unwrap_or(usize::MAX))
    }

    /// The deepest reply level.
    ///
    /// # Errors
    ///
    /// A value that isn't an integer of at least 1.
    pub fn max_depth(&self) -> Result<usize, ConfigError> {
        let depth = integer("comments.max_depth", &self.max_depth, 5, 1)?;
        Ok(usize::try_from(depth).unwrap_or(usize::MAX))
    }

    /// The default order.
    ///
    /// # Errors
    ///
    /// Anything but `latest` or `oldest`.
    pub fn order(&self) -> Result<CommentOrder, ConfigError> {
        let value = or(&self.order, "latest");
        ensure_one_of("comments.order", value, &["latest", "oldest"])?;
        Ok(if value == "oldest" {
            CommentOrder::Oldest
        } else {
            CommentOrder::Latest
        })
    }

    /// The banned words and patterns; empty when unset.
    ///
    /// # Errors
    ///
    /// A value that isn't a JSON list of non-empty strings.
    pub fn blocklist(&self) -> Result<Vec<String>, ConfigError> {
        if blank(&self.blocklist) {
            return Ok(Vec::new());
        }
        let key = "comments.blocklist";
        let expected = "a JSON list of non-empty strings";
        let parsed: serde_json::Value = serde_json::from_str(self.blocklist.trim())
            .map_err(|_| ConfigError::invalid(key, &self.blocklist, expected))?;
        let serde_json::Value::Array(items) = parsed else {
            return Err(ConfigError::invalid(key, &self.blocklist, expected));
        };
        items
            .into_iter()
            .map(|item| match item {
                serde_json::Value::String(entry) if !blank(&entry) => Ok(entry),
                other => Err(ConfigError::invalid(key, other, expected)),
            })
            .collect()
    }

    /// What a blocklisted body does.
    ///
    /// # Errors
    ///
    /// Anything but `reject`, `pending` or `hidden`.
    pub fn blocklist_action(&self) -> Result<BlocklistAction, ConfigError> {
        let value = or(&self.blocklist_action, "reject");
        ensure_one_of("comments.blocklist_action", value, &["reject", "pending", "hidden"])?;
        Ok(match value {
            "pending" => BlocklistAction::Pending,
            "hidden" => BlocklistAction::Hidden,
            _ => BlocklistAction::Reject,
        })
    }

    /// What a soft-deleted comment does to the public thread.
    ///
    /// # Errors
    ///
    /// Anything but `remove` or `placeholder`.
    pub fn deleted_comments(&self) -> Result<DeletedComments, ConfigError> {
        let value = or(&self.deleted_comments, "remove");
        ensure_one_of("comments.deleted_comments", value, &["remove", "placeholder"])?;
        Ok(if value == "placeholder" {
            DeletedComments::Placeholder
        } else {
            DeletedComments::Remove
        })
    }

    /// Whether deleted comments render as placeholders (a bad value reads `remove`; the boot
    /// check refuses it).
    #[must_use]
    pub fn placeholders(&self) -> bool {
        self.deleted_comments()
            .is_ok_and(|mode| mode == DeletedComments::Placeholder)
    }

    /// Whether an upheld report hides its comment.
    ///
    /// # Errors
    ///
    /// A value other than `hide`, `off`, `false` or blank.
    pub fn on_resolved(&self) -> Result<bool, ConfigError> {
        let value = self.moderation_on_resolved.trim();
        if blank(value) || value.eq_ignore_ascii_case("off") || value.eq_ignore_ascii_case("false") {
            return Ok(false);
        }
        ensure_one_of(
            "comments.moderation.on_resolved",
            self.moderation_on_resolved.trim(),
            &["hide"],
        )?;
        Ok(true)
    }

    /// The attachments bucket; blank reads `attachments`.
    #[must_use]
    pub fn attachments_bucket(&self) -> String {
        or(&self.media_attachments_bucket, "attachments").to_owned()
    }

    /// `private` or `public`.
    ///
    /// # Errors
    ///
    /// Anything else, rather than quietly publishing the attachments.
    pub fn attachments_visibility(&self) -> Result<AttachmentVisibility, ConfigError> {
        let value = or(&self.media_visibility, "private");
        ensure_one_of("comments.media.visibility", value, &["private", "public"])?;
        Ok(if value == "public" {
            AttachmentVisibility::Public
        } else {
            AttachmentVisibility::Private
        })
    }

    /// The explicit attachments disk, or `None` to choose one by visibility.
    #[must_use]
    pub fn disk(&self) -> Option<String> {
        (!blank(&self.media_disk)).then(|| self.media_disk.trim().to_owned())
    }

    /// The private attachments' disk; blank reads `local`.
    #[must_use]
    pub fn private_disk(&self) -> String {
        or(&self.media_private_disk, "local").to_owned()
    }

    /// The accepted mime types; empty accepts any type.
    ///
    /// # Errors
    ///
    /// A blank entry in a non-blank list.
    pub fn accepted_mime_types(&self) -> Result<Vec<String>, ConfigError> {
        let key = "comments.media.accepted_mime_types";
        if self.media_accepted_mime_types.iter().all(|value| blank(value)) {
            return Ok(Vec::new());
        }
        self.media_accepted_mime_types
            .iter()
            .map(|value| {
                if blank(value) {
                    Err(ConfigError::invalid(key, value, "expected a list of non-empty strings"))
                } else {
                    Ok(value.trim().to_owned())
                }
            })
            .collect()
    }

    /// The attachment size cap in bytes, or `None` for the media library's own limit.
    ///
    /// # Errors
    ///
    /// A value that isn't an integer of at least 1.
    pub fn max_file_size(&self) -> Result<Option<u64>, ConfigError> {
        if blank(&self.media_max_file_size) {
            return Ok(None);
        }
        let size = integer("comments.media.max_file_size", &self.media_max_file_size, 1, 1)?;
        Ok(Some(u64::try_from(size).unwrap_or(u64::MAX)))
    }

    /// The responsive widths (first occurrence kept), or `None` for the media library's ladder.
    ///
    /// # Errors
    ///
    /// A width that isn't a positive integer.
    pub fn responsive_widths(&self) -> Result<Option<Vec<u32>>, ConfigError> {
        if self.media_responsive_widths.iter().all(|width| blank(width)) {
            return Ok(None);
        }
        let mut widths = Vec::new();
        for width in &self.media_responsive_widths {
            let parsed = whole(width, 1)
                .and_then(|width| u32::try_from(width).ok())
                .ok_or_else(|| {
                    ConfigError::invalid(
                        "comments.media.responsive_widths",
                        width,
                        "expected a list of positive integers",
                    )
                })?;
            if !widths.contains(&parsed) {
                widths.push(parsed);
            }
        }
        Ok(Some(widths))
    }

    /// Minutes a signed attachment URL lives, or `None` for the media library's default.
    ///
    /// # Errors
    ///
    /// A value that isn't an integer of at least 1.
    pub fn temporary_url_lifetime(&self) -> Result<Option<u64>, ConfigError> {
        if blank(&self.media_temporary_url_lifetime) {
            return Ok(None);
        }
        let minutes = integer(
            "comments.media.temporary_url_lifetime",
            &self.media_temporary_url_lifetime,
            5,
            1,
        )?;
        Ok(Some(u64::try_from(minutes).unwrap_or(u64::MAX)))
    }

    /// The variant an inline token renders by default; `""` (the original) when unset.
    #[must_use]
    pub fn inline_default_variant(&self) -> String {
        if blank(&self.media_inline_default_variant) {
            String::new()
        } else {
            self.media_inline_default_variant.clone()
        }
    }

    /// `strip` or `keep` a token whose media is missing.
    ///
    /// # Errors
    ///
    /// Anything else.
    pub fn inline_on_missing(&self) -> Result<OnMissing, ConfigError> {
        let value = or(&self.media_inline_on_missing, "strip");
        ensure_one_of("comments.media.inline.on_missing", value, &["strip", "keep"])?;
        Ok(if value == "keep" {
            OnMissing::Keep
        } else {
            OnMissing::Strip
        })
    }
}
