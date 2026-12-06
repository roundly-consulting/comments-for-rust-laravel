//! The package's one error type, with the PHP twin's (translated) exception messages.

use media_library_for_rust_laravel::MediaError;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use package_toolkit_for_rust_laravel::translation;

/// Everything the comments API can fail with. User-facing messages are the PHP twin's, in the
/// current locale.
#[derive(Debug, Clone, thiserror::Error, laravel::errors::Status)]
#[non_exhaustive]
pub enum CommentsError {
    /// `InvalidCommentBodyException::empty()`: nothing but whitespace.
    #[error("{}", translation::trans("comments::comments.body_empty"))]
    #[status(422)]
    EmptyBody,

    /// `InvalidCommentBodyException::tooLong()`: longer than `COMMENTS_MAX_LENGTH` characters.
    #[error("{}", translation::trans_with("comments::comments.body_too_long", &[("max", &max.to_string())]))]
    #[status(422)]
    BodyTooLong {
        /// The longest body allowed.
        max: usize,
    },

    /// `MaxReplyDepthExceededException`: the reply would sit deeper than `COMMENTS_MAX_DEPTH`.
    #[error("{}", translation::trans_with("comments::comments.max_depth_exceeded", &[("max", &max.to_string())]))]
    #[status(422)]
    MaxDepthExceeded {
        /// The deepest level allowed.
        max: usize,
    },

    /// `CommentRejectedException`: the body matches the blocklist and the action is `reject`.
    #[error("{}", translation::trans("comments::comments.rejected"))]
    #[status(422)]
    Rejected,

    /// `CommentsLockedException`: the subject or the thread is locked.
    #[error("{}", translation::trans("comments::comments.locked"))]
    #[status(423)]
    Locked,

    /// `InvalidCommentParentException`: the parent belongs to another subject.
    #[error("{}", translation::trans("comments::comments.foreign_parent"))]
    #[status(422)]
    ForeignParent,

    /// `UnauthorizedCommentActionException`: the [`CommentPolicy`](crate::CommentPolicy) said no.
    #[error("{}", translation::trans("comments::comments.unauthorized"))]
    #[status(403)]
    Unauthorized,

    /// `InvalidCommentMetaPathException`: a meta path that isn't lowercase dot notation.
    #[error("{}", translation::trans_with("comments::comments.invalid_meta_path", &[("path", path.as_str())]))]
    #[status(422)]
    InvalidMetaPath {
        /// The path given.
        path: String,
    },

    /// `InvalidCommentTransferException`: from a subject onto itself.
    #[error("{}", translation::trans("comments::comments.transfer_same_subject"))]
    #[status(422)]
    TransferSameSubject,

    /// A host model reference whose key isn't one the comments columns hold: an integer
    /// (`COMMENTS_KEY_TYPE=bigint`), a UUID or a ULID with the `uuid-keys` / `ulid-keys` feature,
    /// each in its canonical spelling (`"05"` is refused, `"5"` names row 5). A Rust-only line
    /// (`comments::keys.unsupported_*`, no PHP twin).
    #[error("{}", translation::trans_with(crate::support::keys::unsupported_line(), &[("model", &format!("{}#{}", .0.kind, .0.id))]))]
    #[status(422)]
    UnsupportedKey(ModelRef),

    /// The media library refused or failed an attachment. Its own [`MediaError`] is inside:
    /// [`CommentsError::media`] reads it.
    #[error("{0}")]
    #[status(422)]
    Media(laravel::Error),

    /// A setting the package can't run with (the PHP `InvalidConfigurationException`).
    #[error("{0}")]
    #[status(500)]
    InvalidConfiguration(ConfigError),

    /// A framework error: the database or the container failed.
    #[error("{0}")]
    #[status(500)]
    Framework(laravel::Error),
}

impl From<laravel::Error> for CommentsError {
    fn from(error: laravel::Error) -> Self {
        Self::lift(error)
    }
}

impl From<ConfigError> for CommentsError {
    fn from(error: ConfigError) -> Self {
        Self::InvalidConfiguration(error)
    }
}

impl From<MediaError> for CommentsError {
    fn from(error: MediaError) -> Self {
        match error {
            MediaError::Framework(inner) => Self::lift(inner),
            other => Self::Media(laravel::Error::from(other)),
        }
    }
}

impl From<likes_for_rust_laravel::LikesError> for CommentsError {
    fn from(error: likes_for_rust_laravel::LikesError) -> Self {
        Self::lift(laravel::Error::from(error))
    }
}

impl From<reports_for_rust_laravel::ReportsError> for CommentsError {
    fn from(error: reports_for_rust_laravel::ReportsError) -> Self {
        Self::lift(laravel::Error::from(error))
    }
}

impl CommentsError {
    /// The package error inside a framework error (one that crossed a transaction or a
    /// listener), else the framework error itself.
    #[must_use]
    pub fn lift(error: laravel::Error) -> Self {
        if let Some(comments) = error.downcast_ref::<Self>() {
            return comments.clone();
        }
        if error.downcast_ref::<MediaError>().is_some() {
            return Self::Media(error);
        }
        Self::Framework(error)
    }

    /// The media library's error, when it refused an attachment.
    #[must_use]
    pub fn media(&self) -> Option<&MediaError> {
        match self {
            Self::Media(error) => error.downcast_ref::<MediaError>(),
            _ => None,
        }
    }
}

/// The package error as a framework error, unwrapping a framework error it wrapped.
pub(crate) fn framework(error: CommentsError) -> laravel::Error {
    match error {
        CommentsError::Framework(inner) => inner,
        other => laravel::Error::from(other),
    }
}
