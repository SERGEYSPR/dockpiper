use native_docker_desktop::domain::{
    ConnectionGeneration, ContainerId, ContainerState, ContainerSummary, ImageId, ImageSummary,
    InventorySnapshot, NetworkId, ResourceCategory, ResourceFreshness, run::*,
};

fn fixture() -> (RunDraft, InventorySnapshot) {
    let mut snapshot = InventorySnapshot::loading(ConnectionGeneration(3));
    let image_id = ImageId::new(format!("sha256:{}", "a".repeat(64))).unwrap();
    snapshot.images = ResourceCategory::with_values(vec![ImageSummary {
        id: image_id.clone(),
        repository_tags: vec!["nginx:alpine".into()],
        digests: vec![],
        created_at: None,
        size_bytes: None,
        labels: std::collections::BTreeMap::new(),
    }]);
    snapshot.containers = ResourceCategory::with_values(vec![ContainerSummary {
        id: ContainerId::new("other").unwrap(),
        names: vec!["/taken".into()],
        state: ContainerState::Exited,
        ports: vec![],
        mounts: vec![],
        networks: vec![],
        labels: std::collections::BTreeMap::new(),
        created_at: None,
        status: None,
        health: None,
        image_reference: None,
        image_id: None,
    }]);
    (
        RunDraft {
            generation: snapshot.generation,
            image_id: Some(image_id),
            name: "preview".into(),
            ports: vec![PortDraft {
                host_ip: "127.0.0.1".into(),
                host_port: "8081".into(),
                container_port: "80".into(),
                protocol: Protocol::Tcp,
            }],
            ..RunDraft::default()
        },
        snapshot,
    )
}

#[test]
fn preview_09_and_immutable_request() {
    let (mut draft, snapshot) = fixture();
    let run = draft.validate(&snapshot).unwrap();
    draft.name.clear();
    assert_eq!(
        run.preview(),
        "docker run -d --name preview -p 127.0.0.1:8081:80 nginx:alpine"
    );
    assert_eq!(run.image_id(), &snapshot.images.values[0].id);
    assert_eq!(run.ports()[0].host_port.get(), 8081);
    assert_eq!(run.draft().name, "preview");
}

#[test]
fn missing_changed_stale_and_wrong_session_sources_fail_closed() {
    let (mut draft, mut snapshot) = fixture();
    draft.image_id = None;
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Image
    );
    draft.image_id = ImageId::new("sha256:abc");
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Image
    );
    snapshot.images.values[0].id = draft.image_id.clone().unwrap();
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Image
    );
    let (draft, mut snapshot) = fixture();
    snapshot.generation = snapshot.generation.next();
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Image
    );
    snapshot.generation = draft.generation;
    snapshot.images.freshness = ResourceFreshness::Stale;
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Image
    );
}

#[test]
fn invalid_and_reserved_names_including_stopped_containers() {
    let (mut draft, snapshot) = fixture();
    for name in [
        "",
        "x",
        "taken",
        ".bad",
        "/path",
        "--arg",
        "two words",
        "a\0b",
    ] {
        draft.name = name.into();
        assert_eq!(draft.validate(&snapshot).unwrap_err().field, RunField::Name);
    }
}

#[test]
fn host_bindings_overlap_by_socket_and_protocol() {
    let (mut draft, snapshot) = fixture();
    draft.ports.push(draft.ports[0].clone());
    draft.ports[1].container_port = "81".into();
    for ip in ["127.0.0.1", "0.0.0.0", "::ffff:127.0.0.1"] {
        draft.ports[1].host_ip = ip.into();
        assert_eq!(
            draft.validate(&snapshot).unwrap_err().field,
            RunField::Port(1)
        );
    }
    draft.ports[1].protocol = Protocol::Udp;
    assert!(draft.validate(&snapshot).is_ok());
    draft.ports[1].host_ip = "::1".into();
    assert!(
        draft
            .validate(&snapshot)
            .unwrap()
            .preview()
            .contains("[::1]:8081:81/udp")
    );
    draft.ports[0].host_ip = "::".into();
    draft.ports[1].protocol = Protocol::Tcp;
    assert!(draft.validate(&snapshot).is_err());
}

#[test]
fn reject_invalid_addresses_and_ports() {
    let (mut draft, snapshot) = fixture();
    for bad in ["", "localhost", "[::1]", "1.2.3.400"] {
        draft.ports[0].host_ip = bad.into();
        assert!(draft.validate(&snapshot).is_err());
    }
    draft.ports[0].host_ip = "::1".into();
    for bad in ["", "0", "65536", "+1", "-1", "443/tcp"] {
        draft.ports[0].host_port = bad.into();
        assert!(draft.validate(&snapshot).is_err());
        draft.ports[0].host_port = "65535".into();
        draft.ports[0].container_port = bad.into();
        assert!(draft.validate(&snapshot).is_err());
        draft.ports[0].container_port = "1".into();
        assert!(draft.validate(&snapshot).is_ok());
    }
}

#[test]
fn mounts_require_clean_paths_unique_targets_and_existing_volumes() {
    let (mut draft, snapshot) = fixture();
    draft.mounts.push(MountDraft {
        kind: MountKind::Bind,
        source: "/data".into(),
        target: "/app".into(),
        read_only: true,
    });
    for path in [
        "",
        "/",
        "../data",
        "/data/../bad",
        "/./app",
        "//etc",
        "/x\0y",
    ] {
        draft.mounts[0].source = path.into();
        assert!(draft.validate(&snapshot).is_err());
        draft.mounts[0].source = "/data".into();
        draft.mounts[0].target = path.into();
        assert!(draft.validate(&snapshot).is_err());
        draft.mounts[0].target = "/app".into();
    }
    assert!(draft.validate(&snapshot).is_ok());
    draft.mounts.push(draft.mounts[0].clone());
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Mount(1)
    );
    draft.mounts.remove(1);
    draft.mounts[0].kind = MountKind::Volume;
    draft.mounts[0].source = "missing".into();
    assert!(draft.validate(&snapshot).is_err());
}

#[test]
fn values_never_reach_preview_debug_or_error_messages() {
    let (mut draft, snapshot) = fixture();
    draft.environment = vec![
        ("PLAIN".into(), "secret=value".into()),
        ("EMPTY".into(), String::new()),
    ];
    draft.command = vec!["secret-arg".into()];
    draft.working_dir = "/secret-workdir".into();
    draft.mounts.push(MountDraft {
        kind: MountKind::Bind,
        source: "/secret-source".into(),
        target: "/secret-target".into(),
        read_only: true,
    });
    let run = draft.validate(&snapshot).unwrap();
    assert!(run.preview().contains("-e PLAIN=<redacted>"));
    assert!(!format!("{draft:?} {run:?} {}", run.preview()).contains("secret"));
    assert_eq!(run.draft().environment[0].1, "secret=value");
    for key in ["PLAIN", "0KEY", "secret-key", ""] {
        draft.environment[1].0 = key.into();
        let error = draft.validate(&snapshot).unwrap_err();
        assert_eq!(error.field, RunField::Environment(1));
        assert!(!error.to_string().contains("secret"));
    }
}

#[test]
fn unsupported_combinations_and_options_are_blocked() {
    let (mut draft, snapshot) = fixture();
    draft.network = RunNetwork::None;
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Network
    );
    draft.ports.clear();
    assert!(draft.validate(&snapshot).is_ok());
    draft.network = RunNetwork::Custom(NetworkId::new("host").unwrap());
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Network
    );
    draft.network = RunNetwork::Bridge;
    draft.working_dir = "relative".into();
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Advanced
    );
    draft.working_dir.clear();
    draft.command.push("bad\0arg".into());
    assert_eq!(
        draft.validate(&snapshot).unwrap_err().field,
        RunField::Advanced
    );
}
