//! The JSON resource: no class names, swappable references, placeholders and attachments.

// Integer host keys; `tests/string_keys.rs` covers the `uuid-keys` / `ulid-keys` builds.
#![cfg(not(any(feature = "uuid-keys", feature = "ulid-keys")))]

mod common;

use std::sync::Arc;

use comments_for_rust_laravel::{
    AUTHOR_ROLE, CommentNode, CommentResource, CommentsConfig, EDITOR_ROLE, comments, on, revision_resource,
};
use laravel::testing::prelude::*;
use package_toolkit_for_rust_laravel::async_trait;
use package_toolkit_for_rust_laravel::reference::{ModelRef, RenderReference};
use serde_json::{Value, json};

use common::r;

struct Cards;

#[async_trait]
impl RenderReference for Cards {
    async fn render(&self, role: &str, references: &[ModelRef]) -> laravel::Result<Vec<Value>> {
        Ok(references
            .iter()
            .map(|reference| json!({ "id": reference.id, "role": role, "name": "Ada" }))
            .collect())
    }
}

fn create_history() -> Application {
    common::create_with(&[("COMMENTS_EDIT_HISTORY", "true")])
}

#[laravel::test(app = create_history)]
async fn resources_carry_no_class_names(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let comment = on(r(&post)).by(r(&ada)).body("Hi").post().await?;
    let edited = comments().await?.update(&comment, "Hello", Some(r(&ada))).await?;
    let resource = CommentResource::new()
        .with_author()
        .with_likes(None)
        .with_attachments()
        .with_history(true)
        .render(&CommentNode::new(edited.clone()))
        .await?;
    testing_for_rust_laravel::json::assert_no_class_names(&resource);
    assert_eq!(resource["author"], json!({"id": ada.id, "type": "ActorTestModel"}));
    assert_eq!(
        resource["history"][0]["editor"],
        json!({"id": ada.id, "type": "ActorTestModel"})
    );
    assert_eq!(resource["attachments"], json!([]));
    assert_eq!(resource["likes"]["count"], 0);
    assert!(resource.get("replies").is_none(), "replies only where loaded");
    assert!(resource.get("deleted").is_none(), "deleted only with placeholders");
    let plain = CommentResource::new().render(&CommentNode::new(edited.clone())).await?;
    assert!(plain.get("author").is_none() && plain.get("history").is_none());
    let revisions = edited.revisions().await?;
    let bare = revision_resource(&revisions[0], false).await?;
    assert_eq!(
        bare.as_object().map(|map| map.keys().cloned().collect::<Vec<_>>()),
        Some(vec!["revision".to_owned(), "body".to_owned(), "edited_at".to_owned()])
    );
    Ok(())
}

#[laravel::test(app = create_history)]
async fn the_reference_renderer_can_be_swapped(app: Application) -> laravel::Result<()> {
    app.swap_as(Arc::new(Cards) as Arc<dyn RenderReference>);
    let (post, ada) = (common::post().await?, common::actor().await?);
    let comment = on(r(&post)).by(r(&ada)).body("Hi").post().await?;
    let edited = comments().await?.update(&comment, "Hello", Some(r(&ada))).await?;
    let resource = CommentResource::new()
        .with_author()
        .with_history(true)
        .render(&CommentNode::new(edited))
        .await?;
    assert_eq!(
        resource["author"],
        json!({"id": ada.id, "role": AUTHOR_ROLE, "name": "Ada"})
    );
    assert_eq!(resource["history"][0]["editor"]["role"], EDITOR_ROLE);
    Ok(())
}

#[laravel::test(app = common::create)]
async fn a_placeholder_renders_its_structure_only(app: Application) -> laravel::Result<()> {
    let _ = &app;
    let (post, ada) = (common::post().await?, common::actor().await?);
    let comment = on(r(&post)).by(r(&ada)).body("Secret").post().await?;
    let gone = comments().await?.delete(&comment).await?;
    let mut settings = CommentsConfig::current();
    settings.deleted_comments = "placeholder".to_owned();
    let resource = settings
        .scope(
            CommentResource::new()
                .with_author()
                .with_likes(None)
                .with_history(false)
                .render(&CommentNode::new(gone)),
        )
        .await?;
    assert_eq!(resource["body"], Value::Null);
    assert_eq!(resource["author"], Value::Null);
    assert_eq!(resource["deleted"], true);
    assert!(resource.get("likes").is_none() && resource.get("history").is_none());
    Ok(())
}
