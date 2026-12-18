//! Run only against an isolated Engine with the WR-T050 fixture.
use native_docker_desktop::docker::{
    BollardGatewayFactory, DockerGatewayFactory, EndpointEnvironment, EndpointSettings,
    SystemSocketProbe, resolve_endpoint,
    volume_files::{Kind, Operation, Request, Response},
};
use tokio::sync::{mpsc, oneshot};
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn large_volume_browse_preview_and_download() {
    let Ok(name) = std::env::var("WR_READER_FIXTURE") else {
        return;
    };
    let endpoint = resolve_endpoint(
        &EndpointSettings::default(),
        &EndpointEnvironment::from_process(),
        &SystemSocketProbe,
    )
    .unwrap();
    let gateway = BollardGatewayFactory::default()
        .connect(&endpoint)
        .await
        .unwrap()
        .gateway;
    let volume = gateway
        .list_volumes()
        .await
        .unwrap()
        .into_iter()
        .find(|v| v.name.as_str() == name)
        .unwrap();
    assert_eq!(
        volume
            .labels
            .get("io.github.native-docker-desktop.fixture")
            .map(String::as_str),
        Some("volume-files")
    );
    let (tx, rx) = mpsc::channel(1);
    let cancel = CancellationToken::new();
    let browse = gateway.volume_files(&volume, rx, &cancel);
    let client = async {
        let request = |path: &str, operation| {
            let (reply, result) = oneshot::channel();
            tx.try_send(Request {
                path: path.into(),
                operation,
                reply,
            })
            .unwrap();
            result
        };
        let Ok(Response::Directory {
            entries,
            partial: false,
        }) = request("", Operation::List).await
        else {
            return false;
        };
        assert!(
            entries
                .iter()
                .any(|e| e.path == "base" && e.kind == Kind::Directory)
        );
        assert!(entries.iter().all(|e| !e.path.contains('/')));
        for path in ["link", "pipe", "../reader", "/etc/passwd"] {
            assert!(matches!(
                request(path, Operation::Preview).await,
                Ok(Response::Unavailable)
            ));
        }
        let Response::Directory { entries, .. } =
            request("base/1234", Operation::List).await.unwrap()
        else {
            panic!()
        };
        assert!(
            entries
                .iter()
                .any(|e| e.path == "base/1234/data" && e.size == 64 * 1024 * 1024)
        );
        assert!(matches!(
            request("base/1234/data", Operation::Preview).await,
            Ok(Response::TooLarge)
        ));
        assert!(
            matches!(request("base/1234/postgresql.conf",Operation::Preview).await, Ok(Response::Text(t)) if t == "port = 5432\n")
        );
        let target = tempfile::NamedTempFile::new().unwrap();
        let file = tokio::fs::File::from_std(target.reopen().unwrap());
        assert!(matches!(
            request("base/1234/data", Operation::Download(file)).await,
            Ok(Response::Downloaded)
        ));
        assert_eq!(target.as_file().metadata().unwrap().len(), 64 * 1024 * 1024);
        assert!(
            matches!(request("PG_VERSION",Operation::Preview).await, Ok(Response::Text(t)) if t == "17\n")
        );
        drop(tx);
        true
    };
    let (result, complete) = tokio::join!(browse, client);
    result.unwrap();
    assert!(complete);
}
