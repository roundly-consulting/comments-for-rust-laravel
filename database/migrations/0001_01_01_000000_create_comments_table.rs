//! The comments, their `@mentions` and the subject locks (the PHP twin's
//! `create_comments_table`).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("comments", |table| {
            table.id();
            // Quoted, as the PHP twin writes it: the schema golden compares the DDL default.
            table.boolean("visible").default("1");
            table.string("status").default("approved").index();
            table.foreign_id("parent_id").nullable().index();
            table.nullable_morphs("actor");
            table.morphs("commentable");
            table.text("comment");
            table.timestamp("locked_at").nullable();
            table.timestamps();
            table.soft_deletes();
            table.index(["commentable_type", "commentable_id", "status"]);
        })
        .await?;
    tx.schema()
        .create("comment_mentions", |table| {
            table.id();
            table.foreign_id("comment_id").index();
            table.string("handle");
            table.nullable_morphs("mentionable");
            table.timestamp("notified_at").nullable();
            table.timestamps();
            table.index(["comment_id", "handle"]);
        })
        .await?;
    tx.schema()
        .create("comment_locks", |table| {
            table.id();
            table.morphs("lockable");
            table.timestamps();
            table.unique(["lockable_type", "lockable_id"]);
        })
        .await
}
