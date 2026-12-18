use super::{DockerGateway, InventoryStore, InventoryView};
use crate::domain::{
    ContainerId, GatewayError, GatewayErrorKind, LogRecord, ProjectLogSelection, ProjectLogSource,
    ProjectLogState, ProjectLogs, ResourceFreshness, classify_workloads,
};
use futures_util::{
    StreamExt,
    future::poll_fn,
    stream::{self, BoxStream},
};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
    task::Poll,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tokio::{
    sync::{mpsc, watch},
    task::JoinHandle,
};

pub(super) enum ProjectCommand {
    Clear,
    Retry(ContainerId),
}

#[derive(Default)]
pub(super) struct ProjectObserver {
    active: Option<(
        ProjectLogSelection,
        mpsc::Sender<ProjectCommand>,
        JoinHandle<()>,
    )>,
}

impl ProjectObserver {
    pub(super) async fn stop(&mut self) {
        if let Some((_, _, task)) = self.active.take() {
            task.abort();
            let _ = task.await;
        }
    }

    pub(super) async fn start(
        &mut self,
        gateway: Arc<dyn DockerGateway>,
        store: &InventoryStore,
        selection: ProjectLogSelection,
    ) -> watch::Receiver<ProjectLogs> {
        self.stop().await;
        let (commands, receiver) = mpsc::channel(8);
        let mut inventory = store.subscribe();
        let initial = store.current();
        let mut batch = ProjectLogs::new(selection.clone());
        batch.sources = members(&initial, &selection);
        let (updates, output) = watch::channel(batch.clone());
        let task = tokio::spawn(async move {
            let closed = updates.clone();
            tokio::select! {
                ()=closed.closed()=>{},
                ()=run(gateway,batch,updates,&mut inventory,receiver)=>{},
            }
        });
        self.active = Some((selection, commands, task));
        output
    }

    pub(super) async fn control(&self, selection: &ProjectLogSelection, command: ProjectCommand) {
        if let Some((current, input, _)) = &self.active
            && current == selection
        {
            let _ = input.send(command).await;
        }
    }
}

fn members(
    view: &InventoryView,
    selection: &ProjectLogSelection,
) -> BTreeMap<ContainerId, ProjectLogSource> {
    classify_workloads(&view.snapshot.containers.values, false)
        .projects
        .into_iter()
        .find(|group| group.key == selection.project)
        .map_or_default(|g| selection.sources(&g))
}

type Item = Result<LogRecord, GatewayError>;
struct Read {
    source: Arc<ProjectLogSource>,
    history: bool,
    stream: BoxStream<'static, Item>,
    cursor: Cursor,
}

#[derive(Clone, Copy, Default)]
struct Cursor {
    last: Option<chrono::DateTime<chrono::FixedOffset>>,
    count: usize,
    history_done: bool,
    since: i32,
}

impl Cursor {
    fn start() -> Self {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        Self {
            since: i32::try_from(since).unwrap_or(i32::MAX),
            ..Self::default()
        }
    }
}

fn timestamp(record: &LogRecord) -> Option<chrono::DateTime<chrono::FixedOffset>> {
    chrono::DateTime::parse_from_rfc3339(record.timestamp.as_ref()?).ok()
}

impl Read {
    fn open(
        gateway: Arc<dyn DockerGateway>,
        source: &ProjectLogSource,
        history: bool,
        cursor: Cursor,
    ) -> Self {
        let id = source.id.clone();
        let open = async move {
            let result = if history {
                gateway.stream_logs(&id, false).await
            } else {
                // Engine since has second precision. Drop the overlapping prefix
                // through the last nanosecond timestamp from the finite tail.
                let since = cursor
                    .last
                    .and_then(|t| i32::try_from(t.timestamp()).ok())
                    .unwrap_or(cursor.since);
                gateway.follow_logs_since(&id, since).await
            };
            result.unwrap_or_else(|e| stream::once(async move { Err(e) }).boxed())
        };
        let mut stream = stream::once(open).flatten().boxed();
        if history {
            let deadline = tokio::time::Instant::now() + HISTORY_TIMEOUT;
            stream = stream::unfold(stream, move |mut stream| async move {
                match tokio::time::timeout_at(deadline, stream.next()).await {
                    Ok(item) => item.map(|v| (v, stream)),
                    Err(_) => Some((
                        Err(GatewayError::new(
                            GatewayErrorKind::Timeout,
                            "Log history timed out.",
                        )),
                        stream,
                    )),
                }
            })
            .boxed();
        }
        if let Some(last) = cursor.last {
            stream = stream
                .skip_while(move |item| {
                    std::future::ready(
                        item.as_ref()
                            .is_ok_and(|record| timestamp(record).is_some_and(|t| t <= last)),
                    )
                })
                .boxed();
        }
        Self {
            source: Arc::new(source.clone()),
            history,
            stream,
            cursor,
        }
    }
}

#[cfg(not(test))]
const HISTORY_TIMEOUT: Duration = Duration::from_secs(3);
#[cfg(test)]
const HISTORY_TIMEOUT: Duration = Duration::from_millis(100);

struct Reads {
    gateway: Arc<dyn DockerGateway>,
    queue: VecDeque<Read>,
    cursors: BTreeMap<ContainerId, Cursor>,
}

impl Reads {
    // At most eight futures, polled fairly in one owner. Removing a source
    // drops its socket before opening its replacement, even during connect.
    async fn next(&mut self) -> (Read, Option<Item>) {
        tokio::task::consume_budget().await;
        poll_fn(|cx| {
            for _ in 0..self.queue.len() {
                let mut read = self.queue.pop_front().expect("queue length");
                if let Poll::Ready(item) = read.stream.poll_next_unpin(cx) {
                    return Poll::Ready((read, item));
                }
                self.queue.push_back(read);
            }
            Poll::Pending
        })
        .await
    }

    fn start(&mut self, source: &mut ProjectLogSource, follow: bool) {
        let prior = self.cursors.get(&source.id).copied();
        let history = !prior.is_some_and(|c| c.history_done) || !follow || !source.running;
        source.state = if history {
            ProjectLogState::Loading
        } else {
            ProjectLogState::Following
        };
        self.queue.push_back(Read::open(
            self.gateway.clone(),
            source,
            history,
            prior.unwrap_or_else(Cursor::start),
        ));
    }

    fn apply(
        &mut self,
        logs: &mut ProjectLogs,
        (mut read, item): (Read, Option<Item>),
        initial: bool,
    ) {
        let id = &read.source.id;
        let source = logs.sources.get_mut(id).expect("current source");
        match item {
            Some(Ok(record)) => {
                read.cursor.last = timestamp(&record).or(read.cursor.last);
                read.cursor.count += 1;
                if read.history && read.cursor.count >= 500 {
                    logs.history_limited = true;
                }
                logs.push(read.source.clone(), record, initial);
                self.queue.push_back(read);
            }
            result => {
                if read.history && result.is_none() {
                    read.cursor.history_done = true;
                }
                if result.is_some() || !read.history {
                    logs.interrupted = true;
                }
                self.cursors.insert(id.clone(), read.cursor);
                source.state = match result {
                    Some(Err(error)) => ProjectLogState::Failed(error.safe_message.to_string()),
                    None if read.history => ProjectLogState::Historical,
                    _ => ProjectLogState::Ended,
                };
                if !initial
                    && read.history
                    && source.state == ProjectLogState::Historical
                    && source.running
                    && logs.selection.follow
                {
                    self.start(source, true);
                }
            }
        }
    }

    fn reconcile(
        &mut self,
        logs: &mut ProjectLogs,
        mut current: BTreeMap<ContainerId, ProjectLogSource>,
    ) {
        // Keep surviving readers and their progress when replicas scale.
        let keep = |id: &ContainerId| {
            current
                .get(id)
                .is_some_and(|s| s.state != ProjectLogState::Skipped)
        };
        self.cursors.retain(|id, _| keep(id));
        self.queue.retain(|r| {
            let id = &r.source.id;
            if !keep(id) {
                return false;
            }
            if !r.history && !current[id].running {
                self.cursors.insert(id.clone(), r.cursor);
                return false;
            }
            true
        });
        for (id, source) in &mut current {
            if source.state == ProjectLogState::Skipped {
                continue;
            }
            if let Some(old) = logs
                .sources
                .get(id)
                .filter(|s| s.state != ProjectLogState::Skipped)
            {
                source.state = old.state.clone();
                if !source.running && old.running && source.state == ProjectLogState::Following {
                    source.state = ProjectLogState::Historical;
                }
                if old.running
                    || !source.running
                    || !logs.selection.follow
                    || source.state == ProjectLogState::Loading
                {
                    continue;
                }
            }
            self.start(source, logs.selection.follow);
        }
        logs.sources = current;
    }
}

async fn run(
    gateway: Arc<dyn DockerGateway>,
    mut batch: ProjectLogs,
    updates: watch::Sender<ProjectLogs>,
    inventory: &mut watch::Receiver<InventoryView>,
    mut commands: mpsc::Receiver<ProjectCommand>,
) {
    let mut reads = Reads {
        gateway,
        queue: VecDeque::new(),
        cursors: BTreeMap::new(),
    };
    for source in batch
        .sources
        .values_mut()
        .filter(|s| s.state == ProjectLogState::Loading)
    {
        reads.start(source, false);
    }
    // Publish the sorted history atomically so the GTK console never needs to
    // insert a record into a range already displayed to the reader.
    while !reads.queue.is_empty() {
        let next = reads.next().await;
        reads.apply(&mut batch, next, true);
    }
    let selection = batch.selection.clone();
    if selection.follow {
        for source in batch
            .sources
            .values_mut()
            .filter(|s| s.running && s.state == ProjectLogState::Historical)
        {
            reads.start(source, true);
        }
    }
    updates.send_replace(batch);
    loop {
        tokio::select! {
            result = inventory.changed() => {
                if result.is_err() {
                    break;
                }
                let current = {
                    let view = inventory.borrow_and_update();
                    if view.snapshot.generation != selection.connection {
                        break;
                    }
                    if view.snapshot.containers.freshness != ResourceFreshness::Fresh {
                        continue;
                    }
                    members(&view, &selection)
                };
                updates.send_modify(|logs| reads.reconcile(logs, current));
            }
            command=commands.recv()=>match command {
                None=>break,
                Some(ProjectCommand::Clear)=>updates.send_modify(ProjectLogs::clear),
                Some(ProjectCommand::Retry(id))=>updates.send_modify(|logs|{
                    if let Some(source)=logs.sources.get_mut(&id).filter(|s|matches!(s.state,ProjectLogState::Failed(_)|ProjectLogState::Ended)) {
                        reads.start(source,selection.follow);
                    }
                }),
            },
            next=reads.next()=>updates.send_modify(|logs|reads.apply(logs,next,false)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::compose_container;
    use super::*;
    use crate::{
        docker::{ContainerLogStream, DockerEventStream},
        domain::{
            COMPOSE_SERVICE_LABEL, ComposeProjectName, ContainerState, ContainerSummary,
            EventCursor, ImageSummary, LogChannel, NetworkSummary, VolumeSummary,
        },
    };
    use std::sync::Mutex;

    fn selection(generation: u64) -> ProjectLogSelection {
        ProjectLogSelection {
            connection: crate::domain::ConnectionGeneration::default(),
            generation,
            project: ComposeProjectName::new("demo").unwrap(),
            service: None,
            follow: true,
        }
    }
    fn id(name: &str) -> ContainerId {
        ContainerId::new(name).unwrap()
    }
    fn record(text: &str, time: Option<&str>) -> LogRecord {
        LogRecord {
            channel: LogChannel::Stdout,
            text: text.into(),
            timestamp: time.map(str::to_owned),
        }
    }
    const FIRST: &str = "2026-01-01T00:00:00.001Z";
    const SECOND: &str = "2026-01-01T00:00:00.002Z";

    #[test]
    fn history_ties_missing_time_live_order_and_shared_limits() {
        let mut batch = ProjectLogs::new(selection(1));
        let source = |name: &str| {
            Arc::new(ProjectLogSource {
                id: id(name),
                service: "web".into(),
                label: format!("web / {name}"),
                running: true,
                state: ProjectLogState::Loading,
            })
        };
        for (name, text, time) in [
            ("b", "unknown", None),
            ("a", "later", Some(SECOND)),
            ("b", "b", Some(FIRST)),
            ("a", "one", Some(FIRST)),
            ("a", "two", Some(FIRST)),
        ] {
            batch.push(source(name), record(text, time), true);
        }
        batch.push(source("b"), record("live", Some(FIRST)), false);
        assert_eq!(
            batch
                .logs
                .records()
                .iter()
                .map(|r| r.text.as_str())
                .collect::<Vec<_>>(),
            ["one", "two", "b", "later", "unknown", "live"]
        );
        assert_eq!(batch.source(2).id, id("b"));
        assert_eq!(batch.source(3).id, id("a"));
        for n in 0..2000 {
            batch.push(
                source(if n % 2 == 0 { "a" } else { "b" }),
                record("test", None),
                false,
            );
        }
        assert_eq!(batch.logs.records().len(), 2000);
        assert_eq!(batch.logs.evicted_count(), 6);
        batch.push(
            source("c"),
            record(&"🙂".repeat(300_000), Some(FIRST)),
            false,
        );
        assert!(batch.logs.byte_count() <= 1_048_576);
        assert_eq!(batch.logs.records().len(), 1);
        assert_eq!(batch.source(0).id, id("c"));
        assert_eq!(batch.logs.truncated_count(), 1);
        assert!(batch.incomplete());
    }

    #[derive(Default)]
    struct Gateway {
        live: Arc<Mutex<Vec<ContainerId>>>,
        calls: Mutex<Vec<ContainerId>>,
        failed: std::sync::atomic::AtomicBool,
    }
    struct Active(Arc<Mutex<Vec<ContainerId>>>, ContainerId);
    impl Drop for Active {
        fn drop(&mut self) {
            self.0.lock().unwrap().retain(|id| id != &self.1);
        }
    }

    #[async_trait::async_trait]
    impl DockerGateway for Gateway {
        async fn stream_logs(
            &self,
            id: &ContainerId,
            follow: bool,
        ) -> Result<ContainerLogStream, GatewayError> {
            assert!(!follow);
            self.calls.lock().unwrap().push(id.clone());
            if id.as_str() == "slow" {
                return Ok(stream::pending().boxed());
            }
            Ok(stream::iter([Ok(record("history", Some(FIRST)))]).boxed())
        }
        async fn follow_logs_since(
            &self,
            id: &ContainerId,
            _: i32,
        ) -> Result<ContainerLogStream, GatewayError> {
            if id.as_str() == "fail" && !self.failed.swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                return Ok(stream::iter([Err(GatewayError::new(
                    GatewayErrorKind::StreamInterrupted,
                    "Disconnected",
                ))])
                .boxed());
            }
            assert_ne!(id.as_str(), "stopped");
            self.live.lock().unwrap().push(id.clone());
            let guard = Active(self.live.clone(), id.clone());
            Ok(stream::iter([
                Ok(record("history", Some(FIRST))),
                Ok(record("live", Some(SECOND))),
            ])
            .chain(stream::pending())
            .inspect(move |_| {
                let _ = &guard;
            })
            .boxed())
        }
        async fn list_containers(&self) -> Result<Vec<ContainerSummary>, GatewayError> {
            unreachable!()
        }
        async fn list_images(&self) -> Result<Vec<ImageSummary>, GatewayError> {
            unreachable!()
        }
        async fn list_volumes(&self) -> Result<Vec<VolumeSummary>, GatewayError> {
            unreachable!()
        }
        async fn list_networks(&self) -> Result<Vec<NetworkSummary>, GatewayError> {
            unreachable!()
        }
        async fn subscribe_events(
            &self,
            _: Option<EventCursor>,
        ) -> Result<DockerEventStream, GatewayError> {
            unreachable!()
        }
    }

    fn set_members(store: &InventoryStore, names: &[&str]) {
        store.update(|view| {
            view.snapshot.containers.succeed(
                names
                    .iter()
                    .map(|name| {
                        let state = if *name == "stopped" {
                            ContainerState::Exited
                        } else {
                            ContainerState::Running
                        };
                        let mut c = compose_container(name, state);
                        c.labels
                            .insert(COMPOSE_SERVICE_LABEL.into(), (*name).into());
                        c
                    })
                    .collect(),
            );
        });
    }

    #[tokio::test]
    async fn changing_project_drops_pending_history() {
        let gateway = Arc::new(Gateway::default());
        let store = InventoryStore::default();
        let mut owner = ProjectObserver::default();
        set_members(&store, &["slow"]);
        let old = owner.start(gateway.clone(), &store, selection(1)).await;
        tokio::task::yield_now().await;
        assert_eq!(gateway.calls.lock().unwrap().as_slice(), [id("slow")]);
        let mut next = selection(2);
        next.project = ComposeProjectName::new("other").unwrap();
        let current = owner.start(gateway.clone(), &store, next).await;
        assert!(old.has_changed().is_err());
        assert!(current.borrow().sources.is_empty());
        owner.stop().await;
        assert!(current.has_changed().is_err());
    }

    #[tokio::test]
    async fn capped_members_timeout_failure_switch_and_late_control() {
        let gateway = Arc::new(Gateway::default());
        let store = InventoryStore::default();
        let mut owner = ProjectObserver::default();
        set_members(
            &store,
            &["a", "b", "c", "d", "e", "fail", "slow", "stopped", "z"],
        );
        let mut old = owner.start(gateway.clone(), &store, selection(1)).await;
        {
            let state = tokio::time::timeout(
                Duration::from_secs(2),
                old.wait_for(|logs| {
                    logs.logs.records().len() == 12
                        && matches!(logs.sources[&id("fail")].state, ProjectLogState::Failed(_))
                }),
            )
            .await
            .unwrap()
            .unwrap();
            assert!(matches!(
                state.sources[&id("slow")].state,
                ProjectLogState::Failed(_)
            ));
            assert_eq!(
                state.sources[&id("stopped")].state,
                ProjectLogState::Historical
            );
            assert_eq!(state.sources[&id("z")].state, ProjectLogState::Skipped);
            assert_eq!(gateway.calls.lock().unwrap().len(), 8);
            assert!(state.incomplete());
        }
        owner
            .control(&selection(1), ProjectCommand::Retry(id("fail")))
            .await;
        drop(
            old.wait_for(|logs| logs.logs.records().len() == 13)
                .await
                .unwrap(),
        );
        assert_eq!(gateway.live.lock().unwrap().len(), 6);
        set_members(&store, &["a", "new"]);
        drop(
            old.wait_for(|logs| logs.logs.records().len() == 15)
                .await
                .unwrap(),
        );
        assert_eq!(
            gateway
                .calls
                .lock()
                .unwrap()
                .iter()
                .filter(|v| **v == id("a"))
                .count(),
            1
        );
        assert_eq!(gateway.live.lock().unwrap().len(), 2);
        let mut next = selection(2);
        next.service = Some("new".into());
        let mut current = owner.start(gateway.clone(), &store, next).await;
        assert!(old.has_changed().is_err());
        owner.control(&selection(1), ProjectCommand::Clear).await;
        drop(
            current
                .wait_for(|logs| logs.logs.records().len() == 2)
                .await
                .unwrap(),
        );
        assert_eq!(gateway.live.lock().unwrap().as_slice(), [id("new")]);
        drop(current);
        tokio::task::yield_now().await;
        assert!(gateway.live.lock().unwrap().is_empty());
    }
}
