//! A comment is likeable (the likes crate) and reportable (the reports crate), as the PHP
//! `Comment` implements `Likeable` and `Reportable`.

use likes_for_rust_laravel::{HasLikes, LikeResource};
use package_toolkit_for_rust_laravel::reference::ModelRef;
use reports_for_rust_laravel::HasReports;

use crate::error::CommentsError;
use crate::models::Comment;

impl HasLikes for Comment {}

impl HasReports for Comment {}

impl Comment {
    /// The like payload for an API response (the PHP `likeState()`): the total count, the
    /// viewer's state and the per-reaction breakdown. `None` reads the acting model, a guest when
    /// there is none.
    ///
    /// # Errors
    ///
    /// A likes or database error.
    pub async fn like_state(&self, viewer: Option<ModelRef>) -> Result<LikeResource, CommentsError> {
        Ok(self.to_like_array(viewer).await?)
    }
}
