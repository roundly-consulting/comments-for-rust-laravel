use laravel::model::{Faker, IntoCreate, create, factory, model};
use laravel::time::Timestamp;
use package_toolkit_for_rust_laravel::reference::ModelRef;

/// A subject locked against new and edited comments: one row per subject.
#[model]
pub struct CommentLock {
    /// The key.
    pub id: i64,
    /// The subject's morph name.
    pub lockable_type: String,
    /// The subject's key.
    pub lockable_id: crate::support::keys::HostKey,
    /// When it was locked.
    pub created_at: Option<Timestamp>,
    /// When it last changed.
    pub updated_at: Option<Timestamp>,
}

impl CommentLock {
    /// The locked subject.
    #[must_use]
    pub fn lockable(&self) -> ModelRef {
        ModelRef::new(
            self.lockable_type.clone(),
            crate::support::keys::to_ref(&self.lockable_id),
        )
    }
}

/// Builds subject locks (the PHP `CommentLockFactory`). Give it a subject with
/// [`on`](Self::on); without one it lands on `user#<n>`, a subject no table holds.
#[factory(CommentLock)]
pub struct CommentLockFactory;

impl CommentLockFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<CommentLock> {
        create!(CommentLock {
            lockable_type: "user",
            lockable_id: super::fake_key(fake),
        })
    }

    /// On `subject`.
    ///
    /// # Panics
    ///
    /// When the reference has a non-integer key (the comments columns hold integers).
    #[must_use]
    pub fn on(self, subject: &ModelRef) -> Self {
        let (kind, id) = super::parts(subject);
        self.state(move |lock, _| lock.lockable_type(kind.clone()).lockable_id(id))
    }
}
