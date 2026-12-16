use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("members", |table| {
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
        })
        .await?;
    tx.schema()
        .create("articles", |table| {
            #[cfg(feature = "uuid-keys")]
            table.uuid("id").primary();
            #[cfg(feature = "ulid-keys")]
            table.ulid("id").primary();
        })
        .await
}
