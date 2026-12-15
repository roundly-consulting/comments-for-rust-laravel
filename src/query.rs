//! The read and moderation query (the PHP `CommentQuery`).

use std::collections::HashMap;
use std::fmt;
use std::ops::Deref;
use std::sync::Arc;

use laravel::db::{self, Builder, Condition, Order, col};
use laravel::pagination::Paginator;
use likes_for_rust_laravel::LikedState;
use package_toolkit_for_rust_laravel::reference::ModelRef;
use serde_json::Value;

use crate::config::CommentsConfig;
use crate::error::CommentsError;
use crate::models::Comment;
use crate::support::meta_path;

/// A comment as a query returns it: the row, plus what the query loaded onto it. A model can't
/// carry eager loads or extra columns, so they ride here; it dereferences to the [`Comment`].
#[derive(Debug, Clone)]
pub struct CommentNode {
    /// The comment.
    pub comment: Comment,
    /// Its replies, when they were loaded ([`CommentQuery::with_replies`], the threaded reads):
    /// `None` below the deepest loaded level.
    pub replies: Option<Vec<CommentNode>>,
    /// The viewer's like state ([`CommentQuery::with_liked_state`]).
    pub liked_state: Option<LikedState>,
    /// How many reports it has ([`CommentQuery::with_report_counts`]).
    pub report_count: Option<u64>,
}

impl CommentNode {
    /// A node holding `comment` and nothing loaded.
    #[must_use]
    pub fn new(comment: Comment) -> Self {
        Self {
            comment,
            replies: None,
            liked_state: None,
            report_count: None,
        }
    }

    /// Its replies (empty when none were loaded).
    #[must_use]
    pub fn replies(&self) -> &[CommentNode] {
        self.replies.as_deref().unwrap_or_default()
    }
}

impl Deref for CommentNode {
    type Target = Comment;

    fn deref(&self) -> &Comment {
        &self.comment
    }
}

impl From<Comment> for CommentNode {
    fn from(comment: Comment) -> Self {
        Self::new(comment)
    }
}

/// A value a meta path is compared with: compare with the JSON type you stored (a JSON `5`
/// doesn't equal `"5"`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetaValue {
    /// A string.
    String(String),
    /// An integer.
    Int(i64),
    /// A boolean.
    Bool(bool),
}

impl From<&str> for MetaValue {
    fn from(value: &str) -> Self {
        Self::String(value.to_owned())
    }
}

impl From<String> for MetaValue {
    fn from(value: String) -> Self {
        Self::String(value)
    }
}

impl From<i64> for MetaValue {
    fn from(value: i64) -> Self {
        Self::Int(value)
    }
}

impl From<i32> for MetaValue {
    fn from(value: i32) -> Self {
        Self::Int(i64::from(value))
    }
}

impl From<bool> for MetaValue {
    fn from(value: bool) -> Self {
        Self::Bool(value)
    }
}

type Tap = Arc<dyn Fn(Builder<Comment>) -> Builder<Comment> + Send + Sync>;

#[derive(Clone)]
enum Step {
    Filter(Condition),
    Order(Order),
    Tap(Tap),
}

/// The comments to read or moderate, built step by step and run with [`get`](Self::get),
/// [`paginate`](Self::paginate) or [`count`](Self::count), or acted on in bulk
/// ([`approve_all`](Self::approve_all), …). Start one with
/// [`CommentsApi::query`](crate::CommentsApi::query) / [`for_subject`](crate::CommentsApi::for_subject) /
/// [`by_author`](crate::CommentsApi::by_author).
///
/// Deleted comments are left out unless [`with_deleted`](Self::with_deleted) asks for them, the
/// PHP `SoftDeletes` scope made explicit. A step that can't be built (a bad meta path, a key that
/// isn't an integer) fails the query when it runs, before any row is read or written.
// The flags are independent switches the builder methods set, as the PHP query's fields are.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Default)]
#[must_use]
pub struct CommentQuery {
    // The API the bulk actions go through (`None`: `comments()`).
    api: Option<Arc<dyn crate::CommentsApi>>,
    steps: Vec<Step>,
    error: Option<CommentsError>,
    public_only: bool,
    with_deleted: bool,
    with_replies: bool,
    // Outer: asked for; inner: the viewer (`None`: the acting model).
    #[allow(clippy::option_option)]
    liked_state: Option<Option<ModelRef>>,
    report_counts: bool,
}

impl fmt::Debug for CommentQuery {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("CommentQuery")
            .field("steps", &self.steps.len())
            .field("error", &self.error)
            .field("public_only", &self.public_only)
            .field("with_deleted", &self.with_deleted)
            .field("with_replies", &self.with_replies)
            .finish_non_exhaustive()
    }
}

impl CommentQuery {
    /// Every comment, on every subject; the bulk actions go through
    /// [`comments()`](crate::comments).
    pub fn new() -> Self {
        Self::default()
    }

    /// Every comment, on every subject; the bulk actions go through `api` (the PHP
    /// `new CommentQuery($this)`): what an implementation's [`CommentsApi::query`](crate::CommentsApi::query)
    /// returns so the query runs against it.
    pub fn via(api: Arc<dyn crate::CommentsApi>) -> Self {
        Self {
            api: Some(api),
            ..Self::default()
        }
    }

    fn filter(mut self, condition: Condition) -> Self {
        self.steps.push(Step::Filter(condition));
        self
    }

    fn order(mut self, order: Order) -> Self {
        self.steps.push(Step::Order(order));
        self
    }

    fn fail(mut self, error: CommentsError) -> Self {
        self.error.get_or_insert(error);
        self
    }

    fn try_filter(self, condition: Result<Condition, CommentsError>) -> Self {
        match condition {
            Ok(condition) => self.filter(condition),
            Err(error) => self.fail(error),
        }
    }

    /// On `subject`.
    pub fn for_subject(self, subject: &ModelRef) -> Self {
        self.try_filter(Comment::on(subject))
    }

    /// Written by `author`.
    pub fn by_author(self, author: &ModelRef) -> Self {
        self.try_filter(Comment::by(author))
    }

    /// Approved ones.
    pub fn approved(self) -> Self {
        self.filter(Comment::approved())
    }

    /// Pending ones.
    pub fn pending(self) -> Self {
        self.filter(Comment::pending())
    }

    /// Hidden ones.
    pub fn hidden(self) -> Self {
        self.filter(Comment::hidden())
    }

    /// Only what the public sees: `visible` and approved. With
    /// [`with_replies`](Self::with_replies) (in either order) the loaded replies follow the same
    /// rule at every level.
    pub fn visible(mut self) -> Self {
        self.public_only = true;
        self.filter(Comment::public())
    }

    /// Only comments whose metadata holds `value` at the dot-notation `path`
    /// (`where_meta("tickets.role", "agent")`). Compare with the JSON type you stored.
    pub fn where_meta(self, path: &str, value: impl Into<MetaValue>) -> Self {
        match meta_path::column(path) {
            Ok(column) => self.filter(match value.into() {
                MetaValue::String(value) => col(column).eq(value),
                MetaValue::Int(value) => col(column).eq(value),
                MetaValue::Bool(value) => col(column).eq(value),
            }),
            Err(error) => self.fail(error),
        }
    }

    /// Only comments whose metadata lacks the dot-notation `path`, comments without metadata
    /// included. A key holding JSON `null` is present, not missing.
    pub fn where_meta_missing(self, path: &str) -> Self {
        match meta_path::column(path) {
            Ok(column) => self.filter(!col(column).json_has_key()),
            Err(error) => self.fail(error),
        }
    }

    /// Deleted comments too, at the top level and (with [`with_replies`](Self::with_replies)) in
    /// the loaded replies, so a thread keeps a deleted comment's place. The bulk actions still act
    /// on live comments only.
    pub fn with_deleted(mut self) -> Self {
        self.with_deleted = true;
        self
    }

    /// Top-level comments only.
    pub fn roots_only(self) -> Self {
        self.filter(Comment::roots())
    }

    /// Loads nested replies, `COMMENTS_MAX_DEPTH - 1` levels deep (at least one). On a
    /// [`visible`](Self::visible) query only public replies load (a hidden, pending or invisible
    /// reply and everything below it are left out); without it every reply loads, for a
    /// moderation view.
    pub fn with_replies(mut self) -> Self {
        self.with_replies = true;
        self
    }

    /// Newest first (then any earlier order).
    pub fn newest(self) -> Self {
        self.order(Comment::created_at.desc())
    }

    /// Oldest first.
    pub fn oldest(self) -> Self {
        self.order(Comment::created_at.asc())
    }

    /// Most-liked first (the likes crate's count).
    pub fn order_by_likes_desc(self) -> Self {
        match likes_for_rust_laravel::scopes::likes_count::<Comment>(None) {
            Ok(count) => self.order(count.desc()),
            Err(error) => self.fail(error.into()),
        }
    }

    /// By the likes crate's recency-weighted trending score, highest first.
    pub fn order_by_trending(self) -> Self {
        match likes_for_rust_laravel::scopes::trending_score::<Comment>(None) {
            Ok(score) => self.order(score.desc()),
            Err(error) => self.fail(error.into()),
        }
    }

    /// Loads `viewer`'s like state onto every top-level node in one query. `None` reads the
    /// acting model, a guest when there is none.
    pub fn with_liked_state(mut self, viewer: Option<ModelRef>) -> Self {
        self.liked_state = Some(viewer);
        self
    }

    /// Loads each top-level node's report count, for a moderation queue.
    pub fn with_report_counts(mut self) -> Self {
        self.report_counts = true;
        self
    }

    /// Most-reported first.
    pub fn most_reported(self) -> Self {
        self.order(reports_for_rust_laravel::scopes::report_count::<Comment>(None).desc())
    }

    /// Comments reported more than `threshold` times.
    pub fn reported_more_than(self, threshold: u64) -> Self {
        self.filter(reports_for_rust_laravel::scopes::reported_more_than::<Comment>(
            threshold, None,
        ))
    }

    /// Any refinement of the underlying query, applied in its place among the other steps.
    pub fn tap(mut self, refine: impl Fn(Builder<Comment>) -> Builder<Comment> + Send + Sync + 'static) -> Self {
        self.steps.push(Step::Tap(Arc::new(refine)));
        self
    }

    fn build(&self, ordered: bool) -> Result<Builder<Comment>, CommentsError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        // Every read runs on the application's database: an error, not a panic, outside one.
        package_toolkit_for_rust_laravel::app::ensure_running("CommentQuery")?;
        let mut query = Comment::query();
        if !self.with_deleted {
            query = query.filter(Comment::kept());
        }
        for step in &self.steps {
            query = match step {
                Step::Filter(condition) => query.filter(condition.clone()),
                Step::Order(order) if ordered => query.order_by(order.clone()),
                Step::Order(_) => query,
                Step::Tap(refine) => refine(query),
            };
        }
        // The key breaks ties (and orders an unordered read), so every database returns the rows
        // in the order SQLite gives the PHP twin.
        Ok(if ordered {
            query.order_by(Comment::id.asc())
        } else {
            query
        })
    }

    /// The underlying query (the PHP `query()`), without the reply, like-state and report-count
    /// loads.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built.
    pub fn builder(&self) -> Result<Builder<Comment>, CommentsError> {
        self.build(true)
    }

    /// The matching comments, with what was asked to load.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built, or a database error.
    pub async fn get(&self) -> Result<Vec<CommentNode>, CommentsError> {
        let comments = self.build(true)?.get().await?;
        self.hydrate(comments).await
    }

    /// One page of the matching comments (`page` `None`: the request's `page`), with what was
    /// asked to load.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built, or a database error.
    pub async fn paginate(&self, per_page: u64, page: Option<u64>) -> Result<Paginator<CommentNode>, CommentsError> {
        let paginator = self.build(true)?.paginate(per_page).page(page).await?;
        let (total, per_page, current) = (paginator.total(), paginator.per_page(), paginator.current_page());
        let nodes = self.hydrate(paginator.into_items()).await?;
        Ok(Paginator::new(nodes, total, per_page, current))
    }

    /// How many comments match.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built, or a database error.
    pub async fn count(&self) -> Result<u64, CommentsError> {
        Ok(self.build(false)?.count().await?)
    }

    async fn hydrate(&self, comments: Vec<Comment>) -> Result<Vec<CommentNode>, CommentsError> {
        let mut nodes: Vec<CommentNode> = comments.into_iter().map(CommentNode::new).collect();
        if self.with_replies {
            let levels = CommentsConfig::current().max_depth()?.saturating_sub(1).max(1);
            load_replies(&mut nodes, levels, self.public_only, self.with_deleted).await?;
        }
        if let Some(viewer) = &self.liked_state {
            let refs: Vec<ModelRef> = nodes.iter().map(|node| node.model_ref()).collect();
            let mut states = HashMap::new();
            for chunk in refs.chunks(BOUND) {
                states.extend(likes_for_rust_laravel::liked_states(chunk, viewer.clone(), None).await?);
            }
            for node in &mut nodes {
                node.liked_state = Some(states.get(&node.model_ref()).cloned().unwrap_or_default());
            }
        }
        if self.report_counts {
            let counts = report_counts(&nodes).await?;
            for node in &mut nodes {
                node.report_count = Some(counts.get(&node.id).copied().unwrap_or(0));
            }
        }
        Ok(nodes)
    }

    /// Approves every live match, one by one through the API the query came from (see
    /// [`via`](Self::via)) so each dispatches
    /// [`CommentApproved`](crate::events::CommentApproved); how many.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built, or the first failing approval.
    pub async fn approve_all(&self) -> Result<u64, CommentsError> {
        self.each(Bulk::Approve).await
    }

    /// Hides every live match, one by one through the API; how many.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built, or the first failing hide.
    pub async fn hide_all(&self) -> Result<u64, CommentsError> {
        self.each(Bulk::Hide).await
    }

    /// Deletes every live match, one by one through the API; how many.
    ///
    /// # Errors
    ///
    /// A step that couldn't be built, or the first failing delete.
    pub async fn delete_all(&self) -> Result<u64, CommentsError> {
        self.each(Bulk::Delete).await
    }

    /// Walks the live matches by key, not by offset pages: the action moves rows out of the
    /// filtered set (approving a `pending()` match), so offset pages would skip some.
    async fn each(&self, bulk: Bulk) -> Result<u64, CommentsError> {
        let api: Arc<dyn crate::CommentsApi> = match &self.api {
            Some(api) => Arc::clone(api),
            None => Arc::from(crate::comments().await?),
        };
        let mut affected = 0;
        let mut last = 0_i64;
        loop {
            // `unordered`: an order a `tap` added would otherwise come before the key cursor's
            // (the PHP `reorder()`), and a chunk would skip rows.
            let chunk = self
                .build(false)?
                .unordered()
                .filter(Comment::kept())
                .filter(Comment::id.gt(last))
                .order_by(Comment::id.asc())
                .limit(1000)
                .get()
                .await?;
            let Some(tail) = chunk.last() else {
                return Ok(affected);
            };
            last = tail.id;
            for comment in &chunk {
                match bulk {
                    Bulk::Approve => drop(api.approve(comment).await?),
                    Bulk::Hide => drop(api.hide(comment).await?),
                    Bulk::Delete => drop(api.delete(comment).await?),
                }
                affected += 1;
            }
        }
    }
}

#[derive(Clone, Copy)]
enum Bulk {
    Approve,
    Hide,
    Delete,
}

/// Keys bound per `IN (…)`: a page of thousands of comments stays under every driver's
/// parameter limit (SQLite 32,766, PostgreSQL 65,535).
const BOUND: usize = 1_000;

/// Loads `remaining` levels of replies under `nodes`, level by level.
pub(crate) async fn load_replies(
    nodes: &mut [CommentNode],
    remaining: usize,
    public_only: bool,
    with_deleted: bool,
) -> Result<(), CommentsError> {
    if nodes.is_empty() {
        return Ok(());
    }
    let parents: Vec<i64> = nodes.iter().map(|node| node.id).collect();
    let mut children: Vec<CommentNode> = Vec::new();
    for chunk in parents.chunks(BOUND) {
        let mut query = Comment::query().filter(Comment::parent_id.is_in(chunk.iter().copied().map(Some)));
        if public_only {
            query = query.filter(Comment::public());
        }
        if !with_deleted {
            query = query.filter(Comment::kept());
        }
        children.extend(
            query
                .order_by(Comment::id.asc())
                .get()
                .await?
                .into_iter()
                .map(CommentNode::new),
        );
    }
    // One order across the chunks, as one query would give.
    children.sort_by_key(|child| child.id);
    if remaining > 1 {
        Box::pin(load_replies(&mut children, remaining - 1, public_only, with_deleted)).await?;
    }
    let mut by_parent: HashMap<i64, Vec<CommentNode>> = HashMap::new();
    for child in children {
        if let Some(parent) = child.parent_id {
            by_parent.entry(parent).or_default().push(child);
        }
    }
    for node in nodes {
        node.replies = Some(by_parent.remove(&node.id).unwrap_or_default());
    }
    Ok(())
}

/// The report count of each node, one query per 1,000 nodes.
async fn report_counts(nodes: &[CommentNode]) -> Result<HashMap<i64, u64>, CommentsError> {
    if nodes.is_empty() {
        return Ok(HashMap::new());
    }
    let ids: Vec<i64> = nodes.iter().map(|node| node.id).collect();
    let mut counts = HashMap::with_capacity(ids.len());
    for chunk in ids.chunks(BOUND) {
        let rows: Vec<(i64, i64)> = db::table("comments")
            .select((
                "comments.id",
                reports_for_rust_laravel::scopes::report_count::<Comment>(None).alias("aggregate"),
            ))
            .filter(col("comments.id").is_in(chunk.to_vec()))
            .get()
            .await?;
        counts.extend(
            rows.into_iter()
                .map(|(id, count)| (id, u64::try_from(count).unwrap_or(0))),
        );
    }
    Ok(counts)
}

/// Turns a meta value into JSON (for callers comparing in memory).
impl From<MetaValue> for Value {
    fn from(value: MetaValue) -> Self {
        match value {
            MetaValue::String(value) => Value::String(value),
            MetaValue::Int(value) => Value::from(value),
            MetaValue::Bool(value) => Value::Bool(value),
        }
    }
}
