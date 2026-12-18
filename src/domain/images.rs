use crate::domain::{
    ConnectionGeneration, ContainerId, ContainerState, ContainerSummary, GatewayError,
    GatewayErrorKind, ImageId, ImageSummary, Labels, ResourceFreshness,
};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeMap, time::SystemTime};

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImageDetails {
    pub image_id: ImageId,
    pub architecture: Option<String>,
    pub operating_system: Option<String>,
    pub labels: Labels,
    pub exposed_ports: Vec<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ContainerReference {
    pub container_id: ContainerId,
    pub display_name: String,
    pub state: ContainerState,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub struct ImageView {
    pub image_id: ImageId,
    pub tags: Vec<String>,
    pub digests: Vec<String>,
    pub created_at: Option<i64>,
    pub size_bytes: Option<i64>,
    pub dangling: bool,
    pub references: Vec<ContainerReference>,
}

impl ImageView {
    pub fn preferred_removal_target(&self) -> String {
        self.tags
            .first()
            .cloned()
            .unwrap_or_else(|| self.image_id.as_str().to_owned())
    }

    pub fn can_remove(
        &self,
        images_freshness: ResourceFreshness,
        containers_freshness: ResourceFreshness,
        connected: bool,
    ) -> bool {
        connected
            && matches!(images_freshness, ResourceFreshness::Fresh)
            && matches!(containers_freshness, ResourceFreshness::Fresh)
            && self.references.is_empty()
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ImageRemovalPlan {
    pub connection_generation: ConnectionGeneration,
    pub captured_at: SystemTime,
    pub image_id: ImageId,
    pub exact_reference: String,
    pub known_references: Vec<ContainerReference>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum ImageRemovalRecord {
    Untagged(String),
    Deleted(String),
}

#[derive(Clone, Debug)]
pub struct ImageRemovalResult {
    pub plan: ImageRemovalPlan,
    pub records: Vec<ImageRemovalRecord>,
    pub error: Option<GatewayError>,
}

impl ImageRemovalResult {
    pub fn unavailable(plan: ImageRemovalPlan, error: GatewayError) -> Self {
        Self {
            plan,
            records: Vec::new(),
            error: Some(error),
        }
    }
}

pub fn project_images(images: &[ImageSummary], containers: &[ContainerSummary]) -> Vec<ImageView> {
    let mut views = BTreeMap::<ImageId, ImageView>::new();
    for image in images {
        let view = views.entry(image.id.clone()).or_insert_with(|| ImageView {
            image_id: image.id.clone(),
            tags: Vec::new(),
            digests: Vec::new(),
            created_at: image.created_at,
            size_bytes: image.size_bytes,
            dangling: false,
            references: Vec::new(),
        });
        view.tags.extend(image.repository_tags.iter().cloned());
        view.digests.extend(image.digests.iter().cloned());
        view.created_at = newest(view.created_at, image.created_at);
        view.size_bytes = largest(view.size_bytes, image.size_bytes);
    }

    for view in views.values_mut() {
        view.tags
            .retain(|tag| !tag.is_empty() && tag != "<none>:<none>");
        view.tags.sort_by(|left, right| compare_text(left, right));
        view.tags.dedup();
        view.digests.retain(|digest| !digest.is_empty());
        view.digests
            .sort_by(|left, right| compare_text(left, right));
        view.digests.dedup();
        view.dangling = view.tags.is_empty();
        view.references = containers
            .iter()
            .filter(|container| container_references_image(container, view))
            .map(container_reference)
            .collect();
        view.references.sort_by(|left, right| {
            compare_text(&left.display_name, &right.display_name)
                .then_with(|| left.container_id.cmp(&right.container_id))
        });
        view.references
            .dedup_by(|left, right| left.container_id == right.container_id);
    }

    let mut views: Vec<_> = views.into_values().collect();
    views.sort_by(|left, right| {
        compare_text(image_display_name(left), image_display_name(right))
            .then_with(|| left.image_id.cmp(&right.image_id))
    });
    views
}

/// Captures a removal plan from current, independently refreshed inventories.
///
/// # Errors
///
/// Returns an error when either inventory is stale, the image or exact
/// reference disappeared, or any running or stopped container uses the image.
#[allow(clippy::too_many_arguments)]
pub fn build_image_removal_plan(
    generation: ConnectionGeneration,
    captured_at: SystemTime,
    image_id: &ImageId,
    exact_reference: &str,
    images: &[ImageSummary],
    images_freshness: ResourceFreshness,
    containers: &[ContainerSummary],
    containers_freshness: ResourceFreshness,
) -> Result<ImageRemovalPlan, GatewayError> {
    if !matches!(images_freshness, ResourceFreshness::Fresh)
        || !matches!(containers_freshness, ResourceFreshness::Fresh)
    {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "Refresh images and containers before removing an image.",
        ));
    }
    let views = project_images(images, containers);
    let image = views
        .iter()
        .find(|image| &image.image_id == image_id)
        .ok_or_else(|| {
            GatewayError::new(
                GatewayErrorKind::NotFound,
                "The selected image no longer exists.",
            )
        })?;
    let target_belongs_to_image = exact_reference == image.image_id.as_str()
        || image.tags.iter().any(|tag| tag == exact_reference)
        || image.digests.iter().any(|digest| digest == exact_reference);
    if exact_reference.trim().is_empty() || !target_belongs_to_image {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "The selected image reference changed; review the refreshed image before removing it.",
        ));
    }
    if !image.references.is_empty() {
        let names = image
            .references
            .iter()
            .map(|reference| reference.display_name.as_str())
            .collect::<Vec<_>>()
            .join(", ");
        return Err(GatewayError::new(
            GatewayErrorKind::Conflict,
            format!("This image is referenced by container(s): {names}."),
        ));
    }
    Ok(ImageRemovalPlan {
        connection_generation: generation,
        captured_at,
        image_id: image.image_id.clone(),
        exact_reference: exact_reference.to_owned(),
        known_references: image.references.clone(),
    })
}

fn container_references_image(container: &ContainerSummary, image: &ImageView) -> bool {
    if let Some(image_id) = &container.image_id {
        return image_id == &image.image_id;
    }
    let Some(reference) = container.image_reference.as_deref() else {
        return false;
    };
    same_image_id(reference, image.image_id.as_str())
        || image.tags.iter().any(|tag| tag == reference)
        || image.digests.iter().any(|digest| digest == reference)
}

fn same_image_id(left: &str, right: &str) -> bool {
    left == right
        || left.strip_prefix("sha256:") == Some(right)
        || right.strip_prefix("sha256:") == Some(left)
}

fn container_reference(container: &ContainerSummary) -> ContainerReference {
    ContainerReference {
        container_id: container.id.clone(),
        display_name: container.names.first().map_or_else(
            || container.id.display_short().to_owned(),
            |name| name.strip_prefix('/').unwrap_or(name).to_owned(),
        ),
        state: container.state.clone(),
    }
}

fn image_display_name(image: &ImageView) -> &str {
    image.tags.first().map_or("", String::as_str)
}

fn compare_text(left: &str, right: &str) -> std::cmp::Ordering {
    left.to_ascii_lowercase()
        .cmp(&right.to_ascii_lowercase())
        .then_with(|| left.cmp(right))
}

fn newest(left: Option<i64>, right: Option<i64>) -> Option<i64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (left, right) => left.or(right),
    }
}

fn largest(left: Option<i64>, right: Option<i64>) -> Option<i64> {
    match (left, right) {
        (Some(left), Some(right)) => Some(left.max(right)),
        (left, right) => left.or(right),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(id: &str, tags: &[&str]) -> ImageSummary {
        ImageSummary {
            id: ImageId::new(id).expect("image ID"),
            repository_tags: tags.iter().map(|tag| (*tag).to_owned()).collect(),
            digests: Vec::new(),
            created_at: Some(1),
            size_bytes: Some(2),
            labels: Labels::new(),
        }
    }

    fn container(
        id: &str,
        image_id: Option<&str>,
        image_reference: Option<&str>,
        state: ContainerState,
    ) -> ContainerSummary {
        ContainerSummary {
            id: ContainerId::new(id).expect("container ID"),
            names: vec![format!("/{id}")],
            image_reference: image_reference.map(str::to_owned),
            image_id: image_id.and_then(ImageId::new),
            created_at: None,
            state,
            status: None,
            health: None,
            ports: Vec::new(),
            mounts: Vec::new(),
            networks: Vec::new(),
            labels: Labels::new(),
        }
    }

    #[test]
    fn duplicate_image_records_merge_by_immutable_id() {
        let views = project_images(
            &[
                image("sha256:abc", &["repo:z", "repo:a"]),
                image("sha256:abc", &["repo:a", "repo:b"]),
            ],
            &[],
        );

        assert_eq!(views.len(), 1);
        assert_eq!(views[0].tags, ["repo:a", "repo:b", "repo:z"]);
        assert!(!views[0].dangling);
    }

    #[test]
    fn dangling_image_has_no_fabricated_tag() {
        let views = project_images(&[image("sha256:abc", &["<none>:<none>"])], &[]);

        assert!(views[0].dangling);
        assert_eq!(views[0].tags, Vec::<String>::new());
        assert_eq!(views[0].preferred_removal_target(), "sha256:abc");
    }

    #[test]
    fn running_and_stopped_containers_are_both_references() {
        let views = project_images(
            &[image("sha256:abc", &["repo:latest"])],
            &[
                container(
                    "running",
                    Some("sha256:abc"),
                    Some("repo:old"),
                    ContainerState::Running,
                ),
                container("stopped", None, Some("repo:latest"), ContainerState::Exited),
            ],
        );

        assert_eq!(
            views[0]
                .references
                .iter()
                .map(|reference| reference.display_name.as_str())
                .collect::<Vec<_>>(),
            ["running", "stopped"]
        );
    }

    #[test]
    fn stale_or_used_images_are_not_removable() {
        let views = project_images(
            &[image("sha256:abc", &[])],
            &[container(
                "stopped",
                Some("sha256:abc"),
                None,
                ContainerState::Exited,
            )],
        );
        assert!(!views[0].can_remove(ResourceFreshness::Fresh, ResourceFreshness::Fresh, true));

        let unused = project_images(&[image("sha256:def", &[])], &[]);
        assert!(!unused[0].can_remove(ResourceFreshness::Fresh, ResourceFreshness::Stale, true));
    }

    #[test]
    fn removal_plan_rejects_a_reference_from_an_old_snapshot() {
        let error = build_image_removal_plan(
            ConnectionGeneration::default(),
            SystemTime::now(),
            &ImageId::new("sha256:abc").expect("ID"),
            "repo:old",
            &[image("sha256:abc", &["repo:new"])],
            ResourceFreshness::Fresh,
            &[],
            ResourceFreshness::Fresh,
        )
        .expect_err("old reference must fail");

        assert_eq!(error.kind, GatewayErrorKind::InvalidRequest);
    }
}
