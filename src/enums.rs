//! The package's closed sets, with the PHP twin's values.

use enums_for_rust_laravel::Helpers;
use laravel::prelude::*;
use serde::{Deserialize, Serialize};

/// Where a comment is in moderation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default, Serialize, Deserialize, Enum, Helpers)]
#[serde(rename_all = "snake_case")]
pub enum CommentStatus {
    /// Waiting for a moderator.
    Pending,
    /// Shown (when also `visible`).
    #[default]
    Approved,
    /// Hidden by a moderator, the blocklist or the reports.
    Hidden,
}

impl CommentStatus {
    /// The stored value (`pending`, `approved`, `hidden`).
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Approved => "approved",
            Self::Hidden => "hidden",
        }
    }

    /// Whether it is pending.
    #[must_use]
    pub const fn is_pending(self) -> bool {
        matches!(self, Self::Pending)
    }

    /// Whether it is approved.
    #[must_use]
    pub const fn is_approved(self) -> bool {
        matches!(self, Self::Approved)
    }

    /// Whether it is hidden.
    #[must_use]
    pub const fn is_hidden(self) -> bool {
        matches!(self, Self::Hidden)
    }
}

impl std::fmt::Display for CommentStatus {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(self.as_str())
    }
}
