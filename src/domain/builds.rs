//! Session journal for the Engine's classic build stream. No image inventory inference.
use super::{ConnectionGeneration, ImageId};
use std::{
    collections::VecDeque,
    time::{Duration, Instant, SystemTime},
};

pub const LIMIT: usize = 20;
pub(crate) const MAX_OUTPUT: usize = 256 * 1024;
const MAX_STEPS: usize = 128;

#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub struct Attempt(pub ConnectionGeneration, pub u64);

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    Success(ImageId),
    Failed,
    Canceled,
    Unavailable,
}

impl Outcome {
    pub fn label(&self) -> &'static str {
        match self {
            Self::Success(_) => "Success",
            Self::Failed => "Failed",
            Self::Canceled => "Canceled",
            Self::Unavailable => "Unavailable",
        }
    }
}

pub struct Step {
    pub instruction: String,
    pub cached: bool,
    pub elapsed: Duration,
    start: Duration,
    offset: usize,
}

pub struct Record {
    pub id: Attempt,
    pub tag: String,
    pub platform: String,
    pub started: SystemTime,
    pub steps: Vec<Step>,
    pub output: String,
    pub truncated: bool,
    pub outcome: Option<Outcome>,
    pub elapsed: Duration,
    clock: Instant,
    total: Option<usize>,
}

impl Record {
    pub fn matches(&self, query: &str) -> bool {
        let q = query.trim().to_lowercase();
        self.tag.to_lowercase().contains(&q)
            || self.platform.to_lowercase().contains(&q)
            || format!("#{}", self.id.1).contains(&q)
            || self.status().to_lowercase().contains(&q)
    }

    pub fn status(&self) -> &'static str {
        self.outcome.as_ref().map_or("Running", Outcome::label)
    }

    pub fn step_output(&self, index: usize) -> Option<&str> {
        let step = self.steps.get(index)?;
        let end = self
            .steps
            .get(index + 1)
            .map_or(self.output.len(), |s| s.offset);
        Some(&self.output[step.offset..end])
    }

    fn header<'a>(&self, chunk: &'a str) -> Option<(usize, &'a str)> {
        let (numbers, instruction) = chunk.strip_prefix("Step ")?.split_once(" : ")?;
        let (number, total) = numbers.split_once('/')?;
        let number = number.parse::<usize>().ok()?;
        let total = total.parse::<usize>().ok()?;
        (number == self.steps.len() + 1
            && number <= total
            && self.total.unwrap_or(total) == total
            && !instruction.is_empty()
            && !instruction.contains('\n'))
        .then_some((total, instruction))
    }

    fn tick(&mut self) {
        self.elapsed = self.clock.elapsed();
        if let Some(step) = self.steps.last_mut() {
            step.elapsed = self.elapsed - step.start;
        }
    }

    fn push(&mut self, stream: &str) {
        if self.truncated {
            return;
        }
        if stream.len() > MAX_OUTPUT - self.output.len() {
            self.truncated = true;
            return;
        }
        let chunk = stream.replace('\0', "�");
        if chunk.len() > MAX_OUTPUT - self.output.len() {
            self.truncated = true;
            return;
        }
        if let Some((total, instruction)) = self.header(&chunk) {
            if self.steps.len() == MAX_STEPS {
                self.truncated = true;
                return;
            }
            self.tick();
            self.total = Some(total);
            self.steps.push(Step {
                instruction: instruction.to_owned(),
                cached: false,
                elapsed: Duration::ZERO,
                start: self.elapsed,
                offset: self.output.len(),
            });
        } else if chunk == " ---> Using cache\n" {
            if let Some(step) = self.steps.last_mut() {
                step.cached = true;
            }
        }
        self.output.push_str(&chunk);
    }
}

#[derive(Default)]
pub struct History {
    next: u64,
    records: VecDeque<Record>,
}

impl History {
    pub fn records(&self) -> &VecDeque<Record> {
        &self.records
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }

    pub fn begin(
        &mut self,
        generation: ConnectionGeneration,
        tag: String,
        platform: String,
    ) -> Attempt {
        self.next += 1;
        let id = Attempt(generation, self.next);
        self.records.push_front(Record {
            id,
            tag,
            platform,
            started: SystemTime::now(),
            clock: Instant::now(),
            elapsed: Duration::ZERO,
            outcome: None,
            steps: vec![],
            output: String::new(),
            truncated: false,
            total: None,
        });
        self.records.truncate(LIMIT);
        id
    }

    fn active(&mut self, id: Attempt) -> Option<&mut Record> {
        self.records
            .iter_mut()
            .find(|r| r.id == id && r.outcome.is_none())
    }

    /// Pass each Engine stream field separately, including newline-only events.
    pub fn push(&mut self, id: Attempt, stream: &str) {
        if let Some(record) = self.active(id) {
            record.push(stream);
        }
    }

    pub fn truncate(&mut self, id: Attempt) {
        if let Some(record) = self.active(id) {
            record.truncated = true;
        }
    }

    /// Only the caller verifying the Engine result may attest success.
    pub fn finish(&mut self, id: Attempt, outcome: Outcome) {
        if let Some(record) = self.active(id) {
            record.tick();
            record.outcome = Some(outcome);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const SUCCESS: &str = include_str!("../../tests/fixtures/builds/success.jsonl");
    const CACHED: &str = include_str!("../../tests/fixtures/builds/cached.jsonl");
    const FAILED: &str = include_str!("../../tests/fixtures/builds/failed.jsonl");

    fn replay(history: &mut History, fixture: &str) -> Attempt {
        let id = history.begin(
            ConnectionGeneration(1),
            "wr-t047:test".into(),
            "linux/amd64".into(),
        );
        let mut outcome = Outcome::Unavailable;
        for line in fixture.lines() {
            let item: bollard::models::BuildInfo = serde_json::from_str(line).unwrap();
            if let Some(text) = item.stream {
                history.push(id, &text);
            }
            if let Some(image) = item.aux {
                outcome = Outcome::Success(ImageId::new(image.id.unwrap()).unwrap());
            }
            if let Some(error) = item.error_detail {
                history.push(id, &error.message.unwrap());
                outcome = Outcome::Failed;
            }
        }
        history.finish(id, outcome);
        id
    }

    #[test]
    fn repeated_tag_distinguishes_cache_and_failure() {
        let mut history = History::default();
        let first = replay(&mut history, SUCCESS);
        let second = replay(&mut history, CACHED);
        let failed = replay(&mut history, FAILED);
        assert_ne!(first, second);
        history.finish(failed, Outcome::Canceled);
        let records = history.records();
        assert_eq!(records.len(), 3);
        assert_eq!(records[2].status(), "Success");
        assert!(records[2].steps.iter().all(|s| !s.cached));
        assert_eq!(records[1].outcome, records[2].outcome);
        assert!(records[1].steps[1].cached && records[1].steps[2].cached);
        assert!(records[1].step_output(1).unwrap().contains("Using cache"));
        assert!(records[0].matches(" FAILED ") && records[0].matches("T047"));
        assert_eq!(records[0].steps[3].instruction, "COPY missing /missing");
        assert!(records[0].step_output(3).unwrap().contains("COPY failed"));
        assert!(records[0].steps.iter().map(|s| s.elapsed).sum::<Duration>() <= records[0].elapsed);
    }

    #[test]
    fn missing_provider_and_missing_output_stay_explicit() {
        let mut history = History::default();
        // Engine rejected the requested builder before opening its stream.
        replay(
            &mut history,
            include_str!("../../tests/fixtures/builds/unavailable.json"),
        );
        assert_eq!(history.records()[0].status(), "Unavailable");
        replay(
            &mut history,
            SUCCESS.lines().find(|l| l.contains("aux")).unwrap(),
        );
        assert_eq!(history.records()[0].status(), "Success");
        assert!(history.records()[0].output.is_empty());
        assert!(history.records()[0].steps.is_empty());
    }

    #[test]
    fn retention_and_late_streams_are_bounded_by_attempt() {
        let mut history = History::default();
        let old = replay(&mut history, FAILED);
        history.clear();
        for _ in 0..=LIMIT {
            replay(&mut history, "");
        }
        let id = history.begin(ConnectionGeneration(2), "test".into(), "linux/amd64".into());
        history.push(old, "old");
        history.push(id, &"λ".repeat(MAX_OUTPUT));
        history.finish(id, Outcome::Canceled);
        history.push(id, "late");
        assert_eq!(history.records().len(), LIMIT);
        let record = &history.records()[0];
        assert!(record.truncated && record.output.is_empty());
        assert_eq!(record.status(), "Canceled");
    }
}
