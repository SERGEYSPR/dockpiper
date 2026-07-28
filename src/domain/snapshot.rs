use crate::domain::{
    ConnectionGeneration, ContainerSummary, GatewayError, ImageSummary, NetworkSummary,
    ResourceCategoryKind, VolumeSummary,
};
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceFreshness {
    Loading,
    Fresh,
    Refreshing,
    Stale,
    Unavailable,
}

#[derive(Clone, Debug)]
pub struct ResourceCategory<T> {
    pub values: Vec<T>,
    pub freshness: ResourceFreshness,
    pub refreshed_at: Option<SystemTime>,
    pub last_error: Option<GatewayError>,
}

impl<T> ResourceCategory<T> {
    pub fn loading() -> Self {
        Self {
            values: Vec::new(),
            freshness: ResourceFreshness::Loading,
            refreshed_at: None,
            last_error: None,
        }
    }

    pub fn with_values(values: Vec<T>) -> Self {
        Self {
            values,
            freshness: ResourceFreshness::Fresh,
            refreshed_at: Some(SystemTime::now()),
            last_error: None,
        }
    }

    pub fn begin_refresh(&mut self) {
        self.freshness = if self.values.is_empty() {
            ResourceFreshness::Loading
        } else {
            ResourceFreshness::Refreshing
        };
    }

    pub fn succeed(&mut self, values: Vec<T>) {
        self.values = values;
        self.freshness = ResourceFreshness::Fresh;
        self.refreshed_at = Some(SystemTime::now());
        self.last_error = None;
    }

    pub fn fail(&mut self, error: GatewayError) {
        self.freshness = if self.values.is_empty() {
            ResourceFreshness::Unavailable
        } else {
            ResourceFreshness::Stale
        };
        self.last_error = Some(error);
    }

    pub fn mark_stale(&mut self, error: GatewayError) {
        if !matches!(self.freshness, ResourceFreshness::Unavailable) {
            self.freshness = ResourceFreshness::Stale;
        }
        self.last_error = Some(error);
    }
}

#[derive(Clone, Debug)]
pub struct InventorySnapshot {
    pub generation: ConnectionGeneration,
    pub captured_at: SystemTime,
    pub containers: ResourceCategory<ContainerSummary>,
    pub images: ResourceCategory<ImageSummary>,
    pub volumes: ResourceCategory<VolumeSummary>,
    pub networks: ResourceCategory<NetworkSummary>,
}

impl InventorySnapshot {
    pub fn loading(generation: ConnectionGeneration) -> Self {
        Self {
            generation,
            captured_at: SystemTime::now(),
            containers: ResourceCategory::loading(),
            images: ResourceCategory::loading(),
            volumes: ResourceCategory::loading(),
            networks: ResourceCategory::loading(),
        }
    }

    pub fn category_is_fresh(&self, category: ResourceCategoryKind) -> bool {
        matches!(
            match category {
                ResourceCategoryKind::Containers => self.containers.freshness,
                ResourceCategoryKind::Images => self.images.freshness,
                ResourceCategoryKind::Volumes => self.volumes.freshness,
                ResourceCategoryKind::Networks => self.networks.freshness,
            },
            ResourceFreshness::Fresh
        )
    }
}

#[cfg(test)]
mod tests {
    use super::{ResourceCategory, ResourceFreshness};
    use crate::domain::{GatewayError, GatewayErrorKind};

    #[test]
    fn failed_refresh_preserves_successful_values() {
        let mut category = ResourceCategory::with_values(vec!["kept"]);
        category.fail(GatewayError::new(
            GatewayErrorKind::DaemonUnavailable,
            "Docker stopped responding.",
        ));

        assert_eq!(category.values, vec!["kept"]);
        assert_eq!(category.freshness, ResourceFreshness::Stale);
    }
}
