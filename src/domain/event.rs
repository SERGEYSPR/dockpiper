use crate::domain::{ContainerId, ImageId, NetworkId, VolumeName};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, VecDeque},
    hash::{DefaultHasher, Hash, Hasher},
};

#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd, Serialize, Deserialize)]
pub enum ResourceCategoryKind {
    Containers,
    Images,
    Volumes,
    Networks,
}

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub enum DockerEventAction {
    Create,
    Start,
    Stop,
    Die,
    Destroy,
    Remove,
    Connect,
    Disconnect,
    Update,
    Unknown(String),
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct EventCursor(pub String);

#[derive(Clone, Debug, Eq, Hash, PartialEq, Serialize, Deserialize)]
pub struct DockerEvent {
    pub category: ResourceCategoryKind,
    pub action: DockerEventAction,
    pub actor_id: String,
    pub attributes: BTreeMap<String, String>,
    pub timestamp_seconds: i64,
    pub timestamp_nanos: Option<i64>,
}

impl DockerEvent {
    pub fn invalidated_category(&self) -> ResourceCategoryKind {
        self.category
    }
}

#[allow(dead_code)]
fn _typed_ids_stay_domain_owned(
    _container: ContainerId,
    _image: ImageId,
    _volume: VolumeName,
    _network: NetworkId,
) {
}

#[derive(Clone, Debug)]
pub struct RecentEvent {
    fingerprint: u64,
    pub category: ResourceCategoryKind,
    pub identity: String,
    pub action: &'static str,
    pub timestamp_seconds: i64,
}

#[derive(Clone, Debug, Default)]
pub struct RecentEvents(VecDeque<RecentEvent>);

impl RecentEvents {
    pub fn latest(&self) -> impl ExactSizeIterator<Item = &RecentEvent> {
        self.0.iter().rev().take(4)
    }

    pub(crate) fn record(&mut self, event: &DockerEvent) {
        // Include nanoseconds and secondary actors (e.g. network attachments)
        // in replay detection without retaining the attributes or raw action.
        let mut hasher = DefaultHasher::new();
        event.hash(&mut hasher);
        let fingerprint = hasher.finish();
        if self.0.iter().any(|e| e.fingerprint == fingerprint) {
            return;
        }
        if self.0.len() == 100 {
            self.0.pop_front();
        }
        let identity = event
            .attributes
            .get("name")
            .and_then(|name| resource_identity(name))
            .or_else(|| resource_identity(&event.actor_id))
            .unwrap_or("Unknown target");
        self.0.push_back(RecentEvent {
            fingerprint,
            category: event.category,
            identity: identity.to_owned(),
            action: match &event.action {
                DockerEventAction::Create => "created",
                DockerEventAction::Start => "started",
                DockerEventAction::Stop => "stopped",
                DockerEventAction::Die => "exited",
                DockerEventAction::Destroy | DockerEventAction::Remove => "removed",
                DockerEventAction::Connect => "connected",
                DockerEventAction::Disconnect => "disconnected",
                DockerEventAction::Update => "updated",
                DockerEventAction::Unknown(raw) => match raw.as_str() {
                    "restart" => "restarted",
                    "kill" => "killed",
                    "pause" => "paused",
                    "unpause" => "resumed",
                    "pull" => "pulled",
                    "tag" => "tagged",
                    "delete" => "removed",
                    "mount" => "mounted",
                    "unmount" => "unmounted",
                    _ => "other event",
                },
            },
            timestamp_seconds: event.timestamp_seconds,
        });
    }
}

fn resource_identity(value: &str) -> Option<&str> {
    let name = value.trim_start_matches('/');
    (!name.is_empty()
        && name.len() <= 255
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"_.-:/@".contains(&b)))
    .then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replay_does_not_hide_distinct_same_second_events_or_retain_payloads() {
        let mut history = RecentEvents::default();
        let mut event = DockerEvent {
            category: ResourceCategoryKind::Networks,
            action: DockerEventAction::Connect,
            actor_id: "network-id".into(),
            timestamp_seconds: 1,
            timestamp_nanos: Some(1_000_000_001),
            attributes: BTreeMap::from([
                ("name".into(), "bridge".into()),
                ("container".into(), "first-secret".into()),
            ]),
        };
        history.record(&event);
        event.timestamp_nanos = Some(1_000_000_002);
        history.record(&event);
        event
            .attributes
            .insert("container".into(), "second-secret".into());
        history.record(&event);
        history.record(&event);
        assert_eq!(history.latest().len(), 3);
        assert_eq!(history.latest().next().unwrap().identity, "bridge");

        event
            .attributes
            .insert("name".into(), "unsafe\nsecret".into());
        event.action = DockerEventAction::Unknown("exec_start: secret".into());
        history.record(&event);
        let latest = history.latest().next().unwrap();
        assert_eq!(latest.identity, "network-id");
        assert_eq!(latest.action, "other event");
        assert!(!format!("{history:?}").contains("secret"));

        for i in 0..150 {
            event.actor_id = format!("actor-{i}");
            history.record(&event);
        }
        assert_eq!(history.0.len(), 100);
        assert_eq!(history.0.front().unwrap().identity, "actor-50");
        assert_eq!(
            history
                .latest()
                .map(|e| e.identity.as_str())
                .collect::<Vec<_>>(),
            ["actor-149", "actor-148", "actor-147", "actor-146"]
        );
    }
}
