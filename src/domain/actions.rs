use crate::domain::{ContainerId, GatewayError};
use std::{
    collections::{BTreeMap, BTreeSet},
    time::SystemTime,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionKind {
    Start,
    Stop,
    Restart,
    Remove,
}

impl ActionKind {
    pub fn display(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
            Self::Restart => "restart",
            Self::Remove => "remove",
        }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ContainerTarget {
    pub container_id: ContainerId,
    pub display_name: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ActionRequest {
    pub action: ActionKind,
    pub targets: Vec<ContainerTarget>,
}

impl ActionRequest {
    pub fn new(action: ActionKind, targets: Vec<ContainerTarget>) -> Self {
        Self { action, targets }
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum ActionOutcome {
    Succeeded,
    Skipped,
    Failed,
    Cancelled,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TargetActionResult {
    pub container_id: ContainerId,
    pub display_name: String,
    pub action: ActionKind,
    pub outcome: ActionOutcome,
    pub error: Option<GatewayError>,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BatchOverall {
    Success,
    CompletedWithErrors,
    Cancelled,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct BatchActionResult {
    pub requested_at: SystemTime,
    pub completed_at: SystemTime,
    pub targets: Vec<TargetActionResult>,
    pub overall: BatchOverall,
}

impl BatchActionResult {
    pub fn unavailable(request: &ActionRequest, error: &GatewayError) -> Self {
        let now = SystemTime::now();
        Self {
            requested_at: now,
            completed_at: now,
            targets: request
                .targets
                .iter()
                .map(|target| TargetActionResult {
                    container_id: target.container_id.clone(),
                    display_name: target.display_name.clone(),
                    action: request.action,
                    outcome: ActionOutcome::Failed,
                    error: Some(error.clone()),
                })
                .collect(),
            overall: BatchOverall::CompletedWithErrors,
        }
    }
}

/// Only lifecycle actions with an explicit bulk review are selectable.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum BulkAction {
    Start,
    Stop,
}

impl BulkAction {
    pub fn kind(self) -> ActionKind {
        match self {
            Self::Start => ActionKind::Start,
            Self::Stop => ActionKind::Stop,
        }
    }
}

#[derive(Default)]
pub struct BulkSelection {
    eligible: BTreeMap<ContainerId, (BulkAction, String)>,
    checked: BTreeSet<ContainerId>,
}

impl BulkSelection {
    /// Rebuild from displayed rows only. A transient refresh can suspend
    /// actions without discarding the user's existing checks.
    pub fn reconcile(
        &mut self,
        rows: &[super::WorkloadRow<'_>],
        busy: &BTreeSet<ContainerId>,
        fresh: bool,
    ) {
        self.eligible.clear();
        let mut visible = BTreeSet::new();
        for row in rows {
            let super::WorkloadRow::Container { member, .. } = row else {
                continue;
            };
            let id = &member.container.id;
            if busy.contains(id) {
                continue;
            }
            if !fresh {
                visible.insert(id);
                continue;
            }
            let action = if member.eligibility.can_start {
                BulkAction::Start
            } else if member.eligibility.can_stop {
                BulkAction::Stop
            } else {
                continue;
            };
            self.eligible
                .insert(id.clone(), (action, member.display_name().to_owned()));
        }
        self.checked
            .retain(|id| self.eligible.contains_key(id) || visible.contains(id));
    }

    pub fn select(&mut self, id: Option<&ContainerId>, active: bool) {
        match id {
            Some(id) if active && self.eligible.contains_key(id) => {
                self.checked.insert(id.clone());
            }
            Some(id) => {
                self.checked.remove(id);
            }
            None if active => self.checked = self.eligible.keys().cloned().collect(),
            None => self.checked.clear(),
        }
    }

    pub fn state(&self, id: &ContainerId) -> (bool, bool) {
        (self.checked.contains(id), self.eligible.contains_key(id))
    }

    pub fn counts(&self) -> (usize, usize) {
        (self.checked.len(), self.eligible.len())
    }

    pub fn count_for(&self, action: BulkAction) -> usize {
        self.checked
            .iter()
            .filter(|id| {
                self.eligible
                    .get(*id)
                    .is_some_and(|(kind, _)| *kind == action)
            })
            .count()
    }

    pub fn request(&self, action: BulkAction) -> ActionRequest {
        let mut targets = self
            .checked
            .iter()
            .filter_map(|id| {
                let (eligible, name) = self.eligible.get(id)?;
                (*eligible == action).then(|| ContainerTarget {
                    container_id: id.clone(),
                    display_name: name.clone(),
                })
            })
            .collect::<Vec<_>>();
        targets.sort_by(|a, b| a.display_name.cmp(&b.display_name));
        ActionRequest::new(action.kind(), targets)
    }
}
