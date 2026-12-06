//! Edit history (the PHP twin's 2.1.0 `create_comment_revisions_table`): one row per edit, with
//! the body it replaced. The unique index backs up the row lock the update takes, so two edits
//! can never claim the same revision number.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("comment_revisions", |table| {
            table.id();
            table.foreign_id("comment_id").index();
            table.integer("revision").unsigned();
            table.text("body");
            // `COMMENTS_KEY_TYPE`: the `uuid-keys` / `ulid-keys` feature picks the key column.
            #[cfg(not(any(feature = "ulid-keys", feature = "uuid-keys")))]
            table.nullable_morphs("editor");
            #[cfg(feature = "uuid-keys")]
            table.nullable_uuid_morphs("editor");
            #[cfg(feature = "ulid-keys")]
            table.nullable_ulid_morphs("editor");
            table.timestamps();
            table.unique(["comment_id", "revision"]);
        })
        .await
}
