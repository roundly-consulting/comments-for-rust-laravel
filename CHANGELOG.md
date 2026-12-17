# Changelog

All notable changes to `comments-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`) and the 0.2 roundly crates.
- **Breaking:** with `ulid-keys`, `HostKey` is the framework's `laravel::str::Ulid` (lower case, as PHP's
  `HasUlids` stores it) instead of the toolkit's removed `LowerUlid`. Keys still read all lower or all
  upper case; mixed case is still refused.

## 0.1.0 - 2026-12-16

### Added

- Comments on any model, written through `comments()`, the `CommentsManager`, the actions or the fluent `on(subject)` writer, with `HasComments` / `GivesComments` traits for host models.
- Threaded replies to `COMMENTS_MAX_DEPTH`, a body length limit, and thread and subject locks.
- Moderation: `require_approval`, `approve` / `hide`, a word and `/pattern/` blocklist that rejects, holds or hides, and bulk `approve_all` / `hide_all` / `delete_all` over a query.
- Soft deletes with `restore`, shown as placeholders with `COMMENTS_DELETED_COMMENTS=placeholder`.
- `@mentions` resolved by a host `MentionResolver` (people or groups), notified once per person with `CommentMentioned`, for the comment's whole life: `comment_mentions_sent` remembers who was notified, so an edit that removes a mention and a later edit that adds it back never notify again.
- Edit history (`COMMENTS_EDIT_HISTORY`), metadata with `where_meta` / `where_meta_missing`, and transfers between subjects.
- Likes and reports for comments, with auto-hide on a reports threshold or an upheld report.
- Attachments through the media library, signed URLs for private ones, and inline `[media:UUID]` rendering.
- `CommentResource` JSON with swappable author and editor references, the `CommentsFake` and database assertions.
- The PHP twin's tables, events, messages (en, sk) and JSON, pinned by its contract fixtures.

- UUID and ULID host keys (`COMMENTS_KEY_TYPE=uuid|ulid`, as in PHP) with the `uuid-keys` /
  `ulid-keys` feature; `HostKey` and `host_key_type()` name the build's type.
- `UnsupportedKey` is translated (`comments::keys.unsupported_*`, en and sk).
- `ModelRef`, `RefKey`, `RenderReference`, `async_trait` and the enums' `Helpers` are re-exported,
  so hosts don't add the toolkit or the enums crate for them.
- CI runs the doctests and the string-key builds.

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); migrations take 0.3's `Transaction`.
- With `ulid-keys`, `HostKey` is the toolkit's `LowerUlid`: every `*_id` host column is bound and stored lower
  case, as PHP's `HasUlids` writes it, so rows the PHP twin wrote match on PostgreSQL and SQLite. A ULID key
  now reads in either case (was upper case only); mixed case is still refused.
- `comments()`, every `CommentsManager` call and every `CommentQuery` read return an error outside
  a running application instead of panicking.
- A host key given as text is read only in its canonical spelling: `"5"` names row 5, `"05"`, `"+5"`
  and `" 5"` are `UnsupportedKey` (they were read as 5).

### Fixed

- Loading replies, liked states and report counts onto a list of more than ~32,000 comments no
  longer exceeds the driver's bound-parameter limit (keys are bound 1,000 at a time).
- A blocklist pattern without the `u` flag may hold a non-ASCII character, in a class too
  (`/caf[eé]/`): it matches its UTF-8 bytes, as PCRE does, instead of failing the boot.
- A blocklist entry that opens with a multibyte character (`—spam—`) is a whole word, as in PHP,
  not a pattern between the dashes.
- `Meta::get` (and `meta_value`, `meta_or`, `has_meta`) reads a list index only in its canonical
  spelling: `a.01` and `a.+1` miss, as PHP's `data_get` does.
- `approve_all`, `hide_all` and `delete_all` act on every match when a `tap` orders the query (the
  tapped order used to come before the key cursor, so rows were skipped or acted on twice).
- A mention whose key the build can't store (a group member or a resolved model) is skipped or
  stored as a raw handle instead of failing the write after the comment was stored. Mentions
  resolve before the row is written, and the row and its mention rows commit together.
- `lock()` inside a caller's transaction returns the lock a concurrent call won (it uses the
  framework's find-or-create now, with a savepoint and a locking read).
- A builder or query started from a `CommentsApi` (`fake.on(…)`, `fake.query()`, the manager's)
  runs through that API, as PHP's `new CommentBuilder($this)` does; `CommentBuilder::via` and
  `CommentQuery::via` bind one. The free `on()` / `query()` still go through `comments()`.
