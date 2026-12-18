use crate::{
    docker::DockerGateway,
    domain::{
        ConnectionGeneration, ContainerId, ContainerStatsSample, ContainerStatsView, derive_stats,
    },
};
use futures_util::future::{BoxFuture, select_all};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
    time::{Duration, Instant},
};
use tokio::sync::watch;
use tokio_util::sync::CancellationToken;

const LIMIT: usize = 4;
const INTERVAL: Duration = Duration::from_secs(2);
const TIMEOUT: Duration = Duration::from_secs(4);
const MAX_AGE: Duration = Duration::from_secs(10);

pub(super) type Session = (ConnectionGeneration, Arc<dyn DockerGateway>);
type Viewport = (ConnectionGeneration, BTreeSet<ContainerId>);
type Readings = BTreeMap<ContainerId, (Instant, ContainerStatsView)>;
type Read = BoxFuture<'static, (ContainerId, Option<ContainerStatsSample>)>;

#[derive(Clone)]
pub struct RowStats {
    visible: watch::Sender<Viewport>,
    results: watch::Receiver<(ConnectionGeneration, Readings)>,
}

impl RowStats {
    pub fn show(&self, generation: ConnectionGeneration, ids: BTreeSet<ContainerId>) {
        self.visible.send_if_modified(|current| {
            if current.0 == generation && current.1 == ids {
                return false;
            }
            *current = (generation, ids);
            true
        });
    }

    pub fn current(
        &self,
        generation: ConnectionGeneration,
        id: &ContainerId,
    ) -> Option<ContainerStatsView> {
        let results = self.results.borrow();
        if results.0 != generation {
            return None;
        }
        let (at, point) = results.1.get(id)?;
        (at.elapsed() < MAX_AGE).then(|| point.clone())
    }
}

pub(super) fn start(cancel: CancellationToken) -> (RowStats, watch::Sender<Option<Session>>) {
    let (session, sessions) = watch::channel(None);
    let (visible, requests) = watch::channel(Viewport::default());
    let (out, results) = watch::channel(Default::default());
    tokio::spawn(run(cancel, sessions, requests, out));
    (RowStats { visible, results }, session)
}

// Keep requests outside the inventory command queue and the inspection stream.
// The only state that survives a page or session change is the per-ID cooldown.
async fn run(
    cancel: CancellationToken,
    mut sessions: watch::Receiver<Option<Session>>,
    mut requests: watch::Receiver<Viewport>,
    out: watch::Sender<(ConnectionGeneration, Readings)>,
) {
    let mut pending = BTreeMap::<ContainerId, Read>::new();
    let mut last = BTreeMap::<ContainerId, Instant>::new();
    let mut previous = BTreeMap::<ContainerId, ContainerStatsSample>::new();
    let mut points = Readings::new();
    let mut session: Option<Session> = None;
    let mut visible = Viewport::default();
    loop {
        tokio::select! {
            biased;
            () = cancel.cancelled() => return,
            change = sessions.changed() => {
                if change.is_err() { return; }
                session.clone_from(&sessions.borrow_and_update());
                pending.clear();
                previous.clear();
                points.clear();
                out.send_replace(Default::default());
            }
            change = requests.changed() => {
                if change.is_err() { return; }
                let generation = visible.0;
                visible = requests.borrow_and_update().clone();
                if generation != visible.0 {
                    pending.clear();
                    previous.clear();
                    points.clear();
                }
                pending.retain(|id, _| visible.1.contains(id));
                previous.retain(|id, _| visible.1.contains(id));
                points.retain(|id, _| visible.1.contains(id));
                out.send_replace((visible.0, points.clone()));
            }
            (result, _, _) = async { select_all(pending.values_mut()).await }, if !pending.is_empty() => {
                let (id, sample) = result;
                pending.remove(&id);
                if let Some(sample) = sample {
                    let point = derive_stats(previous.get(&id), &sample);
                    previous.insert(id.clone(), sample);
                    points.insert(id, (Instant::now(), point));
                } else {
                    previous.remove(&id);
                    points.remove(&id);
                }
                out.send_replace((visible.0, points.clone()));
            }
            () = tokio::time::sleep(Duration::from_millis(100)), if !visible.1.is_empty() && session.is_some() => {}
        }
        let Some((generation, gateway)) = &session else {
            continue;
        };
        if *generation != visible.0 {
            pending.clear();
            previous.clear();
            points.clear();
            out.send_replace(Default::default());
            continue;
        }
        last.retain(|id, at| visible.1.contains(id) || at.elapsed() < INTERVAL);
        while pending.len() < LIMIT {
            let Some(id) = visible
                .1
                .iter()
                .filter(|id| {
                    !pending.contains_key(*id)
                        && last.get(*id).is_none_or(|at| at.elapsed() >= INTERVAL)
                })
                .min_by_key(|id| last.get(*id))
                .cloned()
            else {
                break;
            };
            let gateway = gateway.clone();
            last.insert(id.clone(), Instant::now());
            pending.insert(
                id.clone(),
                Box::pin(async move {
                    let sample = tokio::time::timeout(TIMEOUT, gateway.sample_stats(&id))
                        .await
                        .ok()
                        .and_then(Result::ok);
                    (id, sample)
                }),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        docker::DockerEventStream,
        domain::{
            ContainerSummary, EventCursor, GatewayError, ImageSummary, NetworkSummary,
            VolumeSummary,
        },
    };
    use tokio::sync::{mpsc, oneshot};

    struct Gateway(mpsc::UnboundedSender<(ContainerId, oneshot::Sender<ContainerStatsSample>)>);

    #[async_trait::async_trait]
    impl DockerGateway for Gateway {
        async fn sample_stats(
            &self,
            id: &ContainerId,
        ) -> Result<ContainerStatsSample, GatewayError> {
            let (send, receive) = oneshot::channel();
            self.0.send((id.clone(), send)).unwrap();
            Ok(receive.await.unwrap())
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

    #[test]
    fn expired_readings_are_unavailable() {
        let id = ContainerId::new("row").unwrap();
        let generation = ConnectionGeneration(1);
        let point = ContainerStatsView {
            cpu_percent: Some(0.0),
            memory_usage: Some(1),
            ..Default::default()
        };
        let row = (Instant::now().checked_sub(MAX_AGE).unwrap(), point);
        let stats = RowStats {
            visible: watch::channel(Viewport::default()).0,
            results: watch::channel((generation, Readings::from([(id.clone(), row)]))).1,
        };
        assert!(stats.current(generation, &id).is_none());
    }

    #[tokio::test]
    async fn viewport_cancels_reads_and_endpoint_changes_discard_samples() {
        tokio::time::timeout(Duration::from_secs(5), async {
            let cancel = CancellationToken::new();
            let (mut stats, session) = start(cancel.clone());
            let (tx, mut requests) = mpsc::unbounded_channel();
            let first = ConnectionGeneration(1);
            let second = first.next();
            let start = Instant::now();
            session.send_replace(Some((first, Arc::new(Gateway(tx)))));
            stats.show(
                first,
                (0..100)
                    .map(|i| ContainerId::new(format!("row-{i}")).unwrap())
                    .collect(),
            );
            let mut active = Vec::new();
            for _ in 0..LIMIT {
                active.push(requests.recv().await.unwrap());
            }
            assert!(requests.try_recv().is_err());
            let (id, reply) = active.pop().unwrap();
            reply
                .send(ContainerStatsSample {
                    memory_usage: Some(123),
                    ..Default::default()
                })
                .unwrap();
            active.push(requests.recv().await.unwrap());
            assert!(requests.try_recv().is_err());
            let point = stats.current(first, &id).unwrap();
            assert_eq!(point.memory_usage, Some(123));
            assert_eq!(point.cpu_percent, None);
            stats.show(first, BTreeSet::from([id.clone()]));
            for (_, mut request) in active {
                request.closed().await;
            }
            let (_, mut repeat) = requests.recv().await.unwrap();
            assert!(start.elapsed() >= INTERVAL);
            let (tx, mut replacement) = mpsc::unbounded_channel();
            session.send_replace(Some((second, Arc::new(Gateway(tx)))));
            repeat.closed().await;
            while stats.current(first, &id).is_some() {
                stats.results.changed().await.unwrap();
            }
            assert!(stats.current(second, &id).is_none());
            assert!(replacement.try_recv().is_err());
            let next = ContainerId::new("other").unwrap();
            stats.show(second, BTreeSet::from([next.clone()]));
            let (actual, mut read) = replacement.recv().await.unwrap();
            assert_eq!(next, actual);
            stats.show(second, BTreeSet::new());
            read.closed().await;
            cancel.cancel();
        })
        .await
        .unwrap();
    }
}
