use native_docker_desktop::{
    docker::{
        BollardGatewayFactory, DockerGatewayFactory, EndpointEnvironment, EndpointSettings,
        SystemSocketProbe, resolve_endpoint,
    },
    domain::{GatewayErrorKind, ImageId, ImageRemovalRecord, project_images},
    sync::{InventoryStore, Synchronizer},
};
use std::{process::Command, sync::Arc, time::SystemTime};

#[tokio::test]
async fn local_engine_image_inspection_and_safe_removal() {
    if std::env::var_os("RUN_DOCKER_IMAGE_REMOVAL_INTEGRATION").is_none() {
        eprintln!(
            "set RUN_DOCKER_IMAGE_REMOVAL_INTEGRATION=1 to create and remove an isolated image fixture"
        );
        return;
    }

    let suffix = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .expect("system time")
        .as_nanos();
    let tag = format!("native-docker-desktop-im-{suffix}:test");
    let container_name = format!("native-docker-desktop-im-{suffix}");
    let alias = format!("native-docker-desktop-im-{suffix}:second");
    let fixture = Fixture {
        tag: tag.clone(),
        alias: alias.clone(),
        container_name: container_name.clone(),
    };
    let directory = tempfile::tempdir().expect("temporary build context");
    std::fs::write(
        directory.path().join("Dockerfile"),
        format!("FROM scratch\nLABEL io.github.native-docker-desktop.fixture=image-management-{suffix}\nEXPOSE 8080/tcp\n"),
    )
    .expect("fixture Dockerfile");
    docker(&[
        "build",
        "--quiet",
        "--tag",
        &tag,
        directory.path().to_str().expect("UTF-8 path"),
    ]);

    docker(&["tag", &tag, &alias]);
    let endpoint = resolve_endpoint(
        &EndpointSettings::default(),
        &EndpointEnvironment::from_process(),
        &SystemSocketProbe,
    )
    .expect("a supported local endpoint");
    let connected = BollardGatewayFactory::default()
        .connect(&endpoint)
        .await
        .expect("connect to local Docker Engine");
    let images = connected
        .gateway
        .list_images()
        .await
        .expect("image inventory");
    let views = project_images(&images, &[]);
    let image = views
        .iter()
        .find(|image| image.tags.iter().any(|candidate| candidate == &tag))
        .expect("unique fixture image");
    assert!(image.tags.contains(&alias));
    let details = connected
        .gateway
        .inspect_image(&image.image_id)
        .await
        .expect("inspect fixture image");
    assert_eq!(details.operating_system.as_deref(), Some("linux"));
    assert!(details.exposed_ports.iter().any(|port| port == "8080/tcp"));

    verify_concurrent_use_and_untag(&image.image_id, &fixture).await;

    docker(&[
        "create",
        "--name",
        &container_name,
        &tag,
        "/fixture-command",
    ]);
    let conflict = connected
        .gateway
        .remove_image(&tag)
        .await
        .expect_err("a stopped container must block non-forced removal");
    assert_eq!(conflict.kind, GatewayErrorKind::Conflict);

    docker(&["rm", &container_name]);
    let records = connected
        .gateway
        .remove_image(&tag)
        .await
        .expect("remove unused fixture image");
    assert!(records.iter().any(|record| matches!(
        record,
        ImageRemovalRecord::Untagged(reference) if reference == &tag
    )));
    assert!(
        records
            .iter()
            .any(|record| matches!(record, ImageRemovalRecord::Deleted(_)))
    );
    std::mem::forget(fixture);
}

async fn verify_concurrent_use_and_untag(image_id: &ImageId, fixture: &Fixture) {
    let Fixture {
        alias,
        tag,
        container_name,
    } = fixture;
    let store = InventoryStore::default();
    let sync = Synchronizer::new(
        store.clone(),
        Arc::new(BollardGatewayFactory::default()),
        EndpointEnvironment::from_process(),
        Arc::new(SystemSocketProbe),
    )
    .start(EndpointSettings::default());
    let prepare = || sync.prepare_image_removal(image_id.clone(), alias.to_owned());
    let pending = prepare().await.expect("unused image");
    docker(&["create", "--name", container_name, tag, "/fixture-command"]);
    let blocked = sync.remove_image(pending).await;
    assert_eq!(
        blocked.error.expect("concurrent consumer").kind,
        GatewayErrorKind::Conflict
    );
    assert!(blocked.records.is_empty());
    assert_eq!(
        prepare().await.unwrap_err().kind,
        GatewayErrorKind::Conflict
    );
    docker(&["rm", container_name]);
    let untag = sync
        .remove_image(prepare().await.expect("unused again"))
        .await;
    assert!(untag.error.is_none());
    assert_eq!(
        untag.records,
        [ImageRemovalRecord::Untagged(alias.to_owned())]
    );
    let remaining = project_images(&store.current().snapshot.images.values, &[]);
    assert_eq!(
        remaining
            .iter()
            .find(|view| &view.image_id == image_id)
            .unwrap()
            .tags,
        std::slice::from_ref(tag)
    );
    sync.shutdown().await;
}

fn docker(arguments: &[&str]) {
    let output = Command::new("docker")
        .args(arguments)
        .output()
        .expect("run Docker CLI for isolated test fixture");
    assert!(
        output.status.success(),
        "docker {} failed: {}",
        arguments.join(" "),
        String::from_utf8_lossy(&output.stderr)
    );
}

struct Fixture {
    alias: String,
    tag: String,
    container_name: String,
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = Command::new("docker")
            .args(["rm", "--force", &self.container_name])
            .output();
        let _ = Command::new("docker")
            .args(["image", "rm", &self.alias, &self.tag])
            .output();
    }
}
