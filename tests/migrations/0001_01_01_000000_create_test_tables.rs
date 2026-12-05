//! The host fixtures: `actors` (who write, edit and are mentioned) and `posts` (what comments are
//! about), as the PHP twin's test case creates them.

use laravel::db::AnyTransaction;

pub async fn migrate(tx: &mut AnyTransaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("actors", |table| {
            table.id();
        })
        .await?;
    tx.schema()
        .create("posts", |table| {
            table.id();
        })
        .await
}
