//! Who a comment has notified (the PHP twin's 2.2.0 `create_comment_mentions_sent_table`):
//! one row per comment and person, kept when an edit drops the mention, so removing a mention and
//! adding it back never notifies that person again. The unique index is the claim: the insert that
//! wins it is the one that fires `CommentMentioned`.
//!
//! The PHP migration also copies in the mentions notified before it existed; this crate has no
//! earlier install to upgrade, so its table starts empty.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("comment_mentions_sent", |table| {
            table.id();
            table.foreign_id("comment_id");
            // `COMMENTS_KEY_TYPE`: the `uuid-keys` / `ulid-keys` feature picks the key column.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.morphs("mentionable");
            #[cfg(feature = "uuid-keys")]
            table.uuid_morphs("mentionable");
            #[cfg(feature = "ulid-keys")]
            table.ulid_morphs("mentionable");
            table.timestamp("notified_at");
            table
                .unique(["comment_id", "mentionable_type", "mentionable_id"])
                .name("comment_mentions_sent_unique");
        })
        .await
}
