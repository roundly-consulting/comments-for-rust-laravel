<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/comments-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=comments-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/comments-for-rust-laravel/main/art/hero.png" alt="Comments for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/comments-for-rust-laravel"><img src="https://img.shields.io/crates/v/comments-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/comments-for-rust-laravel"><img src="https://img.shields.io/docsrs/comments-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/comments-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/comments-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/comments-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/comments-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=comments-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Comments for Rust Laravel

Threaded, moderated comments for any Laravel Rust model: replies, `@mentions`, a blocklist, locks,
edit history, likes, reports and attachments. The Rust twin of
[comments-for-laravel](https://github.com/roundly-consulting/comments-for-laravel): same tables,
same rules, same JSON.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

```bash
cargo add comments-for-rust-laravel
cargo add approvals-for-rust-laravel   # reports' moderation runs on it
cargo add likes-for-rust-laravel
cargo add media-library-for-rust-laravel
cargo add reports-for-rust-laravel
```

The last four are companions whose providers your app registers. `ModelRef`, `RefKey`,
`async_trait`, `RenderReference` and the enums' `Helpers` come re-exported from this crate, so the
toolkit is no install line.

The crate's `sqlite`, `postgres` and `mysql` features are for its standalone builds, tests and
docs.rs only: your app's own `laravel-rust` driver feature (`database-postgres`, `database-mysql` or
`database-sqlite`) completes the build. Host models keyed by UUID or ULID (`COMMENTS_KEY_TYPE`)
take one key feature in `Cargo.toml`:

```toml
comments-for-rust-laravel = { version = "0.2", features = ["uuid-keys"] } # or "ulid-keys"
```

## Usage

Give comments with one trait, receive them with another, and register the providers (comments
store their attachments with the media library, and are likeable and reportable; reports run on
approvals):

```rust
use comments_for_rust_laravel::{Comment, CommentsServiceProvider, GivesComments, HasComments};

impl HasComments for Post {}
impl GivesComments for User {}

Application::configure().with_providers(|providers| {
    providers.add(MediaLibraryServiceProvider::default().model::<Comment>());
    providers.add(ApprovalsServiceProvider::new()); // reports' moderation runs on approvals
    providers.add(LikesServiceProvider);
    providers.add(ReportsServiceProvider::new().reportable::<Comment>());
    providers.add(CommentsServiceProvider);
});
```

Then write, reply, read and moderate:

```rust
use comments_for_rust_laravel::{comments, for_subject, on};

let comment = on(ModelRef::of(&post)).by(ModelRef::of(&user)).body("Nice write-up!").post().await?;

on(ModelRef::of(&post)).by(ModelRef::of(&author)).reply(&comment).body("Thanks!").post().await?; // a threaded reply

post.threaded_comments().get().await?;                              // the public thread: approved comments + replies
for_subject(&ModelRef::of(&post)).pending().approve_all().await?;   // moderate everything held for review
comments().await?.lock(&ModelRef::of(&post)).await?;                // no new comments on this post
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/comments-for-rust-laravel](https://roundly-consulting.com/open-source/docs/comments-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=comments-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=comments-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=comments-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
