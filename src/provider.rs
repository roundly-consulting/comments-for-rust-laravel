//! The service provider: config, translations, the API, the bundled mention resolver, the
//! migrations and the listeners.

use std::sync::Arc;

use laravel::config::{Config, Env};
use laravel::container::{Container, Registrar};
use laravel::embed::Embedded;
use laravel::foundation::ServiceProvider;
use media_library_for_rust_laravel::ModelRegistry;
use package_toolkit_for_rust_laravel::config::ConfigError;
use package_toolkit_for_rust_laravel::{reference, translation};

use crate::NAMESPACE;
use crate::config::CommentsConfig;
use crate::contract::CommentsApi;
use crate::contracts::{CommentPolicy, MentionResolver, NoMentions};
use crate::error::CommentsError;
use crate::listeners;
use crate::manager::CommentsManager;
use crate::models::Comment;

laravel::db::migrations!(fn migrations = "database/migrations");

static LANG: Embedded = laravel::embed!("resources/lang");

/// Registers the package: config, translations, the [`CommentsApi`], the bundled
/// [`MentionResolver`] (it resolves nobody; bind yours in `with_services`), the migrations, the
/// `CommentCreated` listener and the reports bridge.
///
/// ```no_run
/// # use comments_for_rust_laravel::{Comment, CommentsServiceProvider};
/// # use likes_for_rust_laravel::LikesServiceProvider;
/// # use media_library_for_rust_laravel::MediaLibraryServiceProvider;
/// # use reports_for_rust_laravel::ReportsServiceProvider;
/// # fn app(builder: laravel::foundation::ApplicationBuilder) -> laravel::foundation::ApplicationBuilder {
/// builder.with_providers(|providers| {
///     providers.add(MediaLibraryServiceProvider::default().model::<Comment>());
///     providers.add(LikesServiceProvider::default());
///     providers.add(ReportsServiceProvider::new().reportable::<Comment>());
///     providers.add(CommentsServiceProvider);
/// })
/// # }
/// ```
///
/// Comments own an attachments bucket, so they must be registered with the media library's
/// provider: the application refuses to boot otherwise. With `COMMENTS_AUTHORIZATION` on, a
/// [`CommentPolicy`] must be bound.
#[derive(Debug, Clone, Copy, Default)]
pub struct CommentsServiceProvider;

impl ServiceProvider for CommentsServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        package_toolkit_for_rust_laravel::configure(config, env);
        config.discover(env!("CARGO_CRATE_NAME"), env);
    }

    fn register(&self, app: &mut Registrar) {
        translation::register(NAMESPACE, &LANG);
        reference::register_default(app);
        app.instance_as(Arc::new(CommentsManager) as Arc<dyn CommentsApi>);
        app.instance_as(Arc::new(NoMentions) as Arc<dyn MentionResolver>);
        app.events().listen_at_dispatch(listeners::comment_created);
        app.events().listen_at_dispatch(listeners::report_resolved);
        app.events().listen_at_dispatch(listeners::threshold_reached);
        if app.config().section::<CommentsConfig>().run_migrations {
            app.migrations().add(migrations());
        }
    }

    async fn boot(&self, app: &Container) -> laravel::Result<()> {
        let settings = app.config().section::<CommentsConfig>().clone();
        settings.validate().map_err(CommentsError::InvalidConfiguration)?;
        let registered = match laravel::resolve::<ModelRegistry>().await {
            Ok(registry) => registry.get(<Comment as laravel::model::Model>::META.morph).is_some(),
            Err(_) => false,
        };
        if !registered {
            return Err(CommentsError::InvalidConfiguration(ConfigError::invalid(
                "comments.media",
                "unregistered",
                "comments registered with the media library \
                 (MediaLibraryServiceProvider::default().model::<Comment>())",
            ))
            .into());
        }
        if settings.authorization && laravel::resolve::<dyn CommentPolicy>().await.is_err() {
            return Err(CommentsError::InvalidConfiguration(ConfigError::invalid(
                "COMMENTS_AUTHORIZATION",
                "true",
                "a CommentPolicy bound in with_services (Arc<dyn CommentPolicy>), or authorization off",
            ))
            .into());
        }
        Ok(())
    }
}
