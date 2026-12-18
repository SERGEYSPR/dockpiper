use super::{
    ComposeProjectGroup, ComposeProjectName, ConnectionGeneration, ContainerId, ContainerState,
};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::Arc,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LogChannel {
    Stdout,
    Stderr,
    Combined,
}

#[derive(Clone, Eq, PartialEq)]
pub struct LogRecord {
    pub timestamp: Option<String>,
    pub channel: LogChannel,
    pub text: String,
}

impl std::fmt::Debug for LogRecord {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("LogRecord")
            .field("channel", &self.channel)
            .finish_non_exhaustive()
    }
}

impl LogRecord {
    pub fn byte_len(&self) -> usize {
        self.timestamp.as_ref().map_or(0, String::len) + self.text.len()
    }
}

#[derive(Clone, Debug)]
pub struct BoundedLogBuffer {
    records: VecDeque<LogRecord>,
    row_bytes: VecDeque<usize>,
    byte_count: usize,
    max_records: usize,
    max_bytes: usize,
    evicted_count: u64,
    truncated_count: u64,
}

impl Default for BoundedLogBuffer {
    fn default() -> Self {
        Self::new(2_000, 1_048_576)
    }
}

impl BoundedLogBuffer {
    pub fn new(max_records: usize, max_bytes: usize) -> Self {
        Self {
            records: VecDeque::new(),
            row_bytes: VecDeque::new(),
            byte_count: 0,
            max_records,
            max_bytes,
            evicted_count: 0,
            truncated_count: 0,
        }
    }

    pub fn push(&mut self, record: LogRecord) {
        self.insert(self.records.len(), record, 0);
    }

    fn insert(&mut self, index: usize, mut record: LogRecord, label_bytes: usize) {
        if record.byte_len() + label_bytes > self.max_bytes {
            let header = label_bytes + record.timestamp.as_ref().map_or(0, String::len);
            let mut end = self.max_bytes.saturating_sub(header);
            while !record.text.is_char_boundary(end) {
                end -= 1;
            }
            record.text.truncate(end);
            record.text.shrink_to_fit();
            self.truncated_count = self.truncated_count.saturating_add(1);
        }
        let bytes = record.byte_len() + label_bytes;
        self.row_bytes.insert(index, bytes);
        self.byte_count = self.byte_count.saturating_add(bytes);
        self.records.insert(index, record);
        while self.records.len() > self.max_records || self.byte_count > self.max_bytes {
            if let Some(bytes) = self.row_bytes.pop_front() {
                self.records.pop_front();
                self.byte_count = self.byte_count.saturating_sub(bytes);
                self.evicted_count = self.evicted_count.saturating_add(1);
            } else {
                break;
            }
        }
    }

    pub fn clear(&mut self) {
        self.records.clear();
        self.row_bytes.clear();
        self.byte_count = 0;
        self.evicted_count = 0;
        self.truncated_count = 0;
    }

    pub fn records(&self) -> &VecDeque<LogRecord> {
        &self.records
    }
    pub fn evicted_count(&self) -> u64 {
        self.evicted_count
    }
    pub fn truncated_count(&self) -> u64 {
        self.truncated_count
    }
    pub fn byte_count(&self) -> usize {
        self.byte_count
    }
}

#[cfg(test)]
mod tests {
    use super::{BoundedLogBuffer, LogChannel, LogRecord};

    fn record(text: &str) -> LogRecord {
        LogRecord {
            timestamp: None,
            channel: LogChannel::Stdout,
            text: text.to_owned(),
        }
    }

    #[test]
    fn oversized_utf8_reserves_space_for_time_and_discloses_loss() {
        let mut buffer = BoundedLogBuffer::default();
        buffer.push(record("first"));
        let mut large = record(&"🙂".repeat(300_000));
        large.timestamp = Some("2026-12-14T11:00:00.000000000Z".into());
        buffer.push(large);
        assert_eq!(buffer.records().len(), 1);
        assert!(buffer.records()[0].text.ends_with('🙂'));
        assert!((1_048_573..=1_048_576).contains(&buffer.byte_count()));
        assert_eq!(buffer.evicted_count(), 1);
        assert_eq!(buffer.truncated_count(), 1);
        buffer.clear();
        assert_eq!(
            (
                buffer.byte_count(),
                buffer.evicted_count(),
                buffer.truncated_count()
            ),
            (0, 0, 0)
        );
    }

    #[test]
    fn diagnostics_exclude_messages() {
        assert!(!format!("{:?}", record("sensitive")).contains("sensitive"));
    }

    #[test]
    fn evicts_oldest_records_at_the_configured_bound() {
        let mut buffer = BoundedLogBuffer::new(2, 10);
        buffer.push(record("one"));
        buffer.push(record("two"));
        buffer.push(record("three"));
        assert_eq!(buffer.records().len(), 2);
        assert_eq!(
            buffer.records().front().map(|value| value.text.as_str()),
            Some("two")
        );
        assert_eq!(buffer.evicted_count(), 1);
    }
}

pub const PROJECT_LOG_LIMIT: usize = 8;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectLogSelection {
    pub connection: ConnectionGeneration,
    pub generation: u64,
    pub project: ComposeProjectName,
    pub service: Option<String>,
    pub follow: bool,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ProjectLogState {
    Loading,
    Following,
    Historical,
    Ended,
    Failed(String),
    Skipped,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProjectLogSource {
    pub id: ContainerId,
    pub label: String,
    pub service: String,
    pub running: bool,
    pub state: ProjectLogState,
}

impl ProjectLogSelection {
    pub(crate) fn sources(
        &self,
        group: &ComposeProjectGroup,
    ) -> BTreeMap<ContainerId, ProjectLogSource> {
        group
            .members
            .iter()
            .filter(|m| {
                self.service
                    .as_deref()
                    .is_none_or(|s| s == m.service.as_str())
            })
            .enumerate()
            .map(|(index, member)| {
                let container = &member.container;
                let name = container.names.first().map_or_else(
                    || container.id.display_short(),
                    |n| n.trim_start_matches('/'),
                );
                let service = member.service.as_str().to_owned();
                let source = ProjectLogSource {
                    id: container.id.clone(),
                    label: format!("{service} / {name}"),
                    service,
                    running: matches!(
                        container.state,
                        ContainerState::Running | ContainerState::Paused
                    ),
                    state: if index < PROJECT_LOG_LIMIT {
                        ProjectLogState::Loading
                    } else {
                        ProjectLogState::Skipped
                    },
                };
                (container.id.clone(), source)
            })
            .collect()
    }
}

#[derive(Clone, Debug)]
struct Origin {
    source: Arc<ProjectLogSource>,
    time: Option<chrono::DateTime<chrono::FixedOffset>>,
    sequence: u64,
}

#[derive(Clone, Debug)]
pub struct ProjectLogs {
    pub selection: ProjectLogSelection,
    pub logs: BoundedLogBuffer,
    pub sources: BTreeMap<ContainerId, ProjectLogSource>,
    origins: VecDeque<Origin>,
    next_sequence: u64,
    // A watch receiver may skip the empty snapshot between Clear and new output.
    pub clear_revision: u64,
    pub history_limited: bool,
    pub interrupted: bool,
}

impl ProjectLogs {
    pub(crate) fn new(selection: ProjectLogSelection) -> Self {
        Self {
            selection,
            logs: BoundedLogBuffer::default(),
            sources: BTreeMap::new(),
            origins: VecDeque::new(),
            next_sequence: 0,
            clear_revision: 0,
            history_limited: false,
            interrupted: false,
        }
    }

    /// The original label survives rename or removal of a replica.
    /// # Panics
    /// If index is outside the retained log range.
    pub fn source(&self, index: usize) -> &ProjectLogSource {
        &self.origins[index].source
    }

    pub fn incomplete(&self) -> bool {
        self.history_limited
            || self.interrupted
            || self.logs.evicted_count() > 0
            || self.logs.truncated_count() > 0
            || self.sources.values().any(|s| {
                matches!(
                    s.state,
                    ProjectLogState::Skipped | ProjectLogState::Failed(_) | ProjectLogState::Ended
                )
            })
    }

    pub(crate) fn clear(&mut self) {
        self.logs.clear();
        self.origins.clear();
        self.clear_revision = self.clear_revision.wrapping_add(1);
    }

    pub(crate) fn push(
        &mut self,
        source: Arc<ProjectLogSource>,
        mut record: LogRecord,
        history: bool,
    ) {
        let time = record
            .timestamp
            .as_deref()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok());
        if time.is_none() {
            record.timestamp = None;
        }
        let origin = Origin {
            source,
            time,
            sequence: self.next_sequence,
        };
        self.next_sequence = self.next_sequence.saturating_add(1);
        // Keep only the newest bounded suffix even while histories interleave.
        // Untimed records form a separate trailing group in the initial batch.
        let index = if history {
            self.origins.partition_point(|other| {
                (
                    other.time.is_none(),
                    other.time,
                    &other.source.id,
                    other.sequence,
                ) < (
                    origin.time.is_none(),
                    origin.time,
                    &origin.source.id,
                    origin.sequence,
                )
            })
        } else {
            self.origins.len()
        };
        self.origins.insert(index, origin);
        self.logs
            .insert(index, record, self.origins[index].source.label.len());
        self.origins
            .drain(..self.origins.len() - self.logs.records.len());
    }
}
