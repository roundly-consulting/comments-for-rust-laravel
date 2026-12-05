# Changelog

All notable changes to `comments-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- Comments on any model, written through `comments()`, the `CommentsManager`, the actions or the fluent `on(subject)` writer, with `HasComments` / `GivesComments` traits for host models.
- Threaded replies to `COMMENTS_MAX_DEPTH`, a body length limit, and thread and subject locks.
- Moderation: `require_approval`, `approve` / `hide`, a word and `/pattern/` blocklist that rejects, holds or hides, and bulk `approve_all` / `hide_all` / `delete_all` over a query.
- Soft deletes with `restore`, shown as placeholders with `COMMENTS_DELETED_COMMENTS=placeholder`.
- `@mentions` resolved by a host `MentionResolver` (people or groups), notified once per person with `CommentMentioned`.
- Edit history (`COMMENTS_EDIT_HISTORY`), metadata with `where_meta` / `where_meta_missing`, and transfers between subjects.
- Likes and reports for comments, with auto-hide on a reports threshold or an upheld report.
- Attachments through the media library, signed URLs for private ones, and inline `[media:UUID]` rendering.
- `CommentResource` JSON with swappable author and editor references, the `CommentsFake` and database assertions.
- The PHP twin's tables, events, messages (en, sk) and JSON, pinned by its contract fixtures.

### Fixed

- Loading replies, liked states and report counts onto a list of more than ~32,000 comments no
  longer exceeds the driver's bound-parameter limit (keys are bound 1,000 at a time).
