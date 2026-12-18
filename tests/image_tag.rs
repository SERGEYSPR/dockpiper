use native_docker_desktop::{
    docker::{
        BollardGatewayFactory, EndpointEnvironment, EndpointSettings, SystemSocketProbe,
        registry::LocalTag,
    },
    domain::{GatewayErrorKind, ResourceCategoryKind},
    sync::{InventoryStore, Synchronizer},
};
use std::{sync::Arc, time::Duration};

/// Opt in with an isolated Engine containing wr-fixture and wr-registry.
/// Leaves a successful test alias for independent inspection and cleanup.
#[tokio::test]
async fn isolated_local_tag() {
    if std::env::var("RUN_DOCKER_TAG_FIXTURE").as_deref() != Ok("1") {
        return;
    }
    let store = InventoryStore::default();
    let sync = Synchronizer::new(
        store.clone(),
        Arc::new(BollardGatewayFactory::default()),
        EndpointEnvironment::from_process(),
        Arc::new(SystemSocketProbe),
    )
    .start(EndpointSettings::default());
    let generation = tokio::time::timeout(
        Duration::from_secs(10),
        store.subscribe().wait_for(|view| {
            view.snapshot
                .category_is_fresh(ResourceCategoryKind::Images)
        }),
    )
    .await
    .unwrap()
    .unwrap()
    .snapshot
    .generation;
    let lookup = |reference: &str| {
        store
            .current()
            .snapshot
            .images
            .values
            .iter()
            .find(|img| img.repository_tags.iter().any(|tag| tag == reference))
            .map(|img| img.id.clone())
    };
    let source = lookup("wr-fixture:local").unwrap();
    let other = lookup("wr-registry:local").unwrap();
    assert_ne!(source, other);
    let alias = LocalTag::new("127.0.0.1:51354/team/wr-t042", "RC_1").unwrap();
    assert!(lookup(&alias.exact()).is_none());
    assert!(LocalTag::new("wr-fixture", "-bad").is_err());
    assert!(
        sync.for_generation(generation.next())
            .tag_image(&source, &alias)
            .await
            .is_err()
    );
    let sync = sync.for_generation(generation);
    sync.tag_image(&source, &alias).await.unwrap();
    for id in [&source, &other] {
        assert_eq!(
            sync.tag_image(id, &alias).await.unwrap_err().kind,
            GatewayErrorKind::Conflict
        );
        assert_eq!(lookup(&alias.exact()).as_ref(), Some(&source));
        assert_eq!(lookup("wr-fixture:local").as_ref(), Some(&source));
        assert_eq!(lookup("wr-registry:local").as_ref(), Some(&other));
    }
    sync.cancel();
}
