use native_docker_desktop::{
    docker::{
        BollardGatewayFactory, DockerGatewayFactory, EndpointEnvironment, EndpointSettings,
        SystemSocketProbe, resolve_endpoint,
    },
    domain::{ContainerId, classify_workloads, filter_workloads},
};
use std::collections::HashSet;

#[tokio::test]
async fn local_engine_inventory_is_normalized_and_unique() {
    if std::env::var_os("RUN_DOCKER_INTEGRATION").is_none() {
        eprintln!("set RUN_DOCKER_INTEGRATION=1 to run against the local Docker Engine");
        return;
    }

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

    let (containers, images, volumes, networks) = tokio::join!(
        connected.gateway.list_containers(),
        connected.gateway.list_images(),
        connected.gateway.list_volumes(),
        connected.gateway.list_networks(),
    );
    let containers = containers.expect("container inventory");
    let ids: HashSet<&ContainerId> = containers.iter().map(|container| &container.id).collect();

    assert_eq!(
        ids.len(),
        containers.len(),
        "each container must appear once"
    );
    let workloads = classify_workloads(&containers, true);
    let visible = filter_workloads(&workloads, "");
    let visible_count = visible.standalone.len()
        + visible
            .projects
            .iter()
            .map(|project| project.members.len())
            .sum::<usize>();
    assert_eq!(
        visible_count,
        containers.len(),
        "an empty workload search must preserve every Engine container"
    );
    eprintln!(
        "normalized {} Engine containers into {} visible workload rows",
        containers.len(),
        visible_count
    );
    images.expect("image inventory");
    volumes.expect("volume inventory");
    networks.expect("network inventory");
}
