//! Comment attachments, stored by the media library under the comment (the PHP
//! `HasCommentMedia`), and inline `[media:UUID]` rendering (the PHP `CommentBodyMediaRenderer`).
//!
//! Register comments with the media library's provider so it knows the attachments bucket:
//! `MediaLibraryServiceProvider::default().model::<Comment>()`. The bucket is built from the
//! `COMMENTS_MEDIA_*` settings once the configuration is final.

use std::collections::BTreeMap;
use std::time::Duration;

use laravel::config::Config;
use laravel::time::Moment;
use media_library_for_rust_laravel::data::Visibility;
use media_library_for_rust_laravel::support::responsive::generated_widths;
use media_library_for_rust_laravel::{HasMedia, Media, MediaBucket, MediaBuckets, TemporaryUrlOptions};

use crate::config::{AttachmentVisibility, CommentsConfig, OnMissing};
use crate::error::CommentsError;
use crate::models::Comment;
use crate::support::tokens;

/// The responsive variant name of `width`, as the media library stores it.
fn responsive_name(width: u32) -> String {
    format!("responsive-{width}")
}

/// PHP's `e()`: `htmlspecialchars($value, ENT_QUOTES)`.
fn e(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&#039;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            other => escaped.push(other),
        }
    }
    escaped
}

impl HasMedia for Comment {
    fn register_media_buckets_with(buckets: &mut MediaBuckets, config: &Config) {
        let settings = config.get::<CommentsConfig>().cloned().unwrap_or_default();
        // The settings were checked when the application booted; a bad value reads its default.
        let visibility = settings
            .attachments_visibility()
            .unwrap_or(AttachmentVisibility::Private);
        // Attachments hold inline media of any type (images render responsively, other files as
        // links), so the bucket stays mime-open unless the host narrows it.
        let mut bucket = MediaBucket::new(settings.attachments_bucket()).with_visibility(match visibility {
            AttachmentVisibility::Public => Visibility::Public,
            AttachmentVisibility::Private => Visibility::Private,
        });
        let accepted = settings.accepted_mime_types().unwrap_or_default();
        if !accepted.is_empty() {
            bucket = bucket.accepts_mime_types(accepted);
        }
        if let Ok(Some(size)) = settings.max_file_size() {
            bucket = bucket.max_file_size(size);
        }
        if let Some(disk) = settings.disk() {
            bucket = bucket.use_disk(disk);
        } else if visibility == AttachmentVisibility::Private {
            // A private attachment must not land on the media library's default disk, the
            // web-served `public` one, where it is reachable without a signed URL. Its variants
            // follow it.
            let disk = settings.private_disk();
            bucket = bucket.use_disk(disk.clone()).storing_variants_on_disk(disk);
        }
        // `None` leaves the media library's own ladder; an explicit list overrides it.
        bucket = bucket.responsive_widths(settings.responsive_widths().ok().flatten());
        buckets.add(bucket);
    }
}

/// The variant to serve: the requested one when it was generated for this attachment, else the
/// original (`""`). The media library refuses a variant it never generated.
fn servable_variant(media: &Media, variant: &str) -> String {
    if !variant.is_empty() && media.has_generated_variant(variant) {
        variant.to_owned()
    } else {
        String::new()
    }
}

impl Comment {
    /// The attachments bucket's name.
    #[must_use]
    pub fn attachments_bucket() -> String {
        CommentsConfig::current().attachments_bucket()
    }

    /// Every attachment, images and other files, in bucket order.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn attachments(&self) -> Result<Vec<Media>, CommentsError> {
        Ok(self.media().get(&Self::attachments_bucket()).await?)
    }

    /// Whether it has an attachment.
    ///
    /// # Errors
    ///
    /// A database error.
    pub async fn has_attachments(&self) -> Result<bool, CommentsError> {
        Ok(self.media().has(&Self::attachments_bucket()).await?)
    }

    /// The URL of every attachment, each by its own visibility (see
    /// [`resolve_attachment_url`](Self::resolve_attachment_url)). `variant` is served where it
    /// was generated, the original elsewhere, so one mixed list never fails.
    ///
    /// # Errors
    ///
    /// A database or media error.
    pub async fn attachment_urls(&self, variant: &str) -> Result<Vec<String>, CommentsError> {
        let mut urls = Vec::new();
        for media in self.attachments().await? {
            urls.push(self.resolve_attachment_url(&media, variant).await?);
        }
        Ok(urls)
    }

    /// A short-lived signed URL for an attachment (`COMMENTS_MEDIA_TEMPORARY_URL_LIFETIME`
    /// minutes, else the media library's default).
    ///
    /// # Errors
    ///
    /// A media error.
    pub async fn attachment_url(&self, media: &Media, variant: &str) -> Result<String, CommentsError> {
        let variant = servable_variant(media, variant);
        let expiry = CommentsConfig::current()
            .temporary_url_lifetime()?
            .map(|minutes| Moment::from(Duration::from_secs(minutes.saturating_mul(60))));
        Ok(media_library_for_rust_laravel::media_library()
            .await?
            .temporary_url(media, &variant, expiry, TemporaryUrlOptions::default())
            .await?)
    }

    /// The URL to serve an attachment at, by its own visibility: a public one gets its public
    /// (CDN-rewritable) URL, a private one a short-lived signed URL, never a public one. A variant
    /// it hasn't generated falls back to the original.
    ///
    /// # Errors
    ///
    /// A media error.
    pub async fn resolve_attachment_url(&self, media: &Media, variant: &str) -> Result<String, CommentsError> {
        let variant = servable_variant(media, variant);
        if media.is_private() {
            return self.attachment_url(media, &variant).await;
        }
        Ok(media_library_for_rust_laravel::media_library()
            .await?
            .url(media, &variant)
            .await?)
    }

    /// The body with its inline `[media:UUID]` / `[media:UUID|variant]` tokens expanded into
    /// responsive images and links from the comment's own attachments, never any other media.
    /// One query over the referenced UUIDs; a missing UUID is stripped or kept
    /// (`COMMENTS_MEDIA_INLINE_ON_MISSING`), an ungenerated variant renders the responsive image.
    /// With `COMMENTS_MEDIA_INLINE_ENABLED` off the body comes back as it is.
    ///
    /// **The text around the tokens is NOT escaped**: only the generated `<img>` / `<a>` markup
    /// is. Never print it for user-written comments unless the text is known to be safe: escape
    /// it when you write the comment (the tokens survive), or pass the output through an HTML
    /// sanitizer that allows only the generated tags.
    ///
    /// # Errors
    ///
    /// A database or media error.
    pub async fn render_body(&self) -> Result<String, CommentsError> {
        let settings = CommentsConfig::current();
        if !settings.media_inline_enabled {
            return Ok(self.comment.clone());
        }
        let found = tokens::tokens(&self.comment);
        if found.is_empty() {
            return Ok(self.comment.clone());
        }
        let wanted = tokens::extract_uuids(&self.comment);
        let media: Vec<Media> = self
            .attachments()
            .await?
            .into_iter()
            .filter(|media| wanted.iter().any(|uuid| *uuid == media.uuid.to_string()))
            .collect();
        let default_variant = settings.inline_default_variant();
        let on_missing = settings.inline_on_missing()?;
        let mut rendered = Vec::with_capacity(found.len());
        for token in &found {
            let variant = if token.variant.is_empty() {
                default_variant.clone()
            } else {
                token.variant.clone()
            };
            rendered.push(match media.iter().find(|media| media.uuid.to_string() == token.uuid) {
                Some(media) => self.render_media(media, &variant).await?,
                None if on_missing == OnMissing::Keep => self.comment[token.start..token.end].to_owned(),
                None => String::new(),
            });
        }
        let mut rendered = rendered.into_iter();
        Ok(tokens::replace(&self.comment, |_| rendered.next().unwrap_or_default()))
    }

    async fn render_media(&self, media: &Media, variant: &str) -> Result<String, CommentsError> {
        if !media.is_image() {
            return Ok(format!(
                "<a href=\"{}\">{}</a>",
                e(&self.resolve_attachment_url(media, "").await?),
                e(&media.name)
            ));
        }
        // The token's variant is the author's to choose: only one generated for this image is
        // served; anything else renders the responsive image.
        if !variant.is_empty() && media.has_generated_variant(variant) {
            return Ok(format!(
                "<img src=\"{}\" alt=\"{}\">",
                e(&self.resolve_attachment_url(media, variant).await?),
                e(&media.name)
            ));
        }
        if !media.is_private() {
            // Public media keep the media library's own tag (CDN rewriting included).
            let attributes = BTreeMap::from([("alt".to_owned(), media.name.clone())]);
            return Ok(media_library_for_rust_laravel::media_library()
                .await?
                .responsive_image(media, "", &attributes)
                .await?);
        }
        // The same tag with every URL signed.
        let widths = generated_widths(media);
        let src = match widths.first() {
            Some(width) => self.resolve_attachment_url(media, &responsive_name(*width)).await?,
            None => self.resolve_attachment_url(media, "").await?,
        };
        let mut pairs: Vec<(&str, String)> = vec![("src", src)];
        if !widths.is_empty() {
            let mut entries = Vec::new();
            for width in &widths {
                entries.push(format!(
                    "{} {width}w",
                    self.resolve_attachment_url(media, &responsive_name(*width)).await?
                ));
            }
            pairs.push(("srcset", entries.join(", ")));
        }
        pairs.push(("alt", media.name.clone()));
        if let Some(placeholder) = media.placeholder_data_uri() {
            pairs.push((
                "style",
                format!("background-size:cover;background-image:url('{placeholder}')"),
            ));
        }
        let mut tag = String::from("<img");
        for (name, value) in pairs {
            tag.push(' ');
            tag.push_str(name);
            tag.push_str("=\"");
            tag.push_str(&e(&value));
            tag.push('"');
        }
        tag.push('>');
        Ok(tag)
    }
}
