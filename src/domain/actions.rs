use crate::domain::{ContainerId, GatewayError};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ActionKind {
    Start,
    Stop,
    Remove,
}

impl ActionKind {
    pub fn display(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Stop => "stop",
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
