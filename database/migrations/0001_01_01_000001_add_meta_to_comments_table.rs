//! Free-form metadata on a comment (the PHP twin's 1.1.0 `add_meta_to_comments_table`).

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("comments", |table| {
            table.jsonb("meta").nullable();
        })
        .await
}
