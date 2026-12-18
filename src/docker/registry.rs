//! Anonymous Distribution v2 registries shared by the desktop and a local Engine.
use crate::domain::{GatewayError, GatewayErrorKind as Kind};
use http_body_util::{BodyExt, Empty, Limited};
use hyper::{Request, body::Bytes};
use hyper_util::{client::legacy::Client, rt::TokioExecutor};
use sha2::{Digest, Sha256};
use std::{fmt::Write as _, num::NonZeroU16, time::Duration};

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RegistryReference {
    repository: String,
    tag: String,
}

impl RegistryReference {
    /// # Errors
    /// Requires a loopback port, a repository path and an explicit tag.
    pub fn new(port: NonZeroU16, name: &str, tag: &str) -> Result<Self, GatewayError> {
        let repository = format!("127.0.0.1:{port}/{name}");
        if repository.len() > 255 || !valid_repository(name) || !valid_tag(tag) {
            return Err(GatewayError::new(
                Kind::InvalidRequest,
                "Choose a valid repository and an explicit tag.",
            ));
        }
        Ok(Self {
            repository,
            tag: tag.to_owned(),
        })
    }

    pub fn from_local_tag(exact: &str) -> Option<Self> {
        let (repository, tag) = exact.rsplit_once(':')?;
        let (port, name) = repository.strip_prefix("127.0.0.1:")?.split_once('/')?;
        let target = Self::new(port.parse().ok()?, name, tag).ok()?;
        (target.exact() == exact).then_some(target)
    }

    pub(super) async fn manifest(&self) -> Result<Option<(String, String)>, GatewayError> {
        let (registry, name) = self
            .repository
            .split_once('/')
            .expect("validated repository");
        let request = Request::get(format!("http://{registry}/v2/{name}/manifests/{}", self.tag))
            .header("Accept", "application/vnd.docker.distribution.manifest.v2+json, application/vnd.oci.image.manifest.v1+json, application/vnd.docker.distribution.manifest.list.v2+json, application/vnd.oci.image.index.v1+json")
            .body(Empty::<Bytes>::new()).map_err(|_| invalid_manifest())?;
        tokio::time::timeout(Duration::from_secs(8), async {
            let response = Client::builder(TokioExecutor::new())
                .build_http()
                .request(request)
                .await
                .map_err(|_| invalid_manifest())?;
            let status = response.status().as_u16();
            match status {
                200 | 404 => (),
                401 | 403 => return Err(denied()),
                _ => return Err(invalid_manifest()),
            }
            let (parts, body) = response.into_parts();
            let bytes = Limited::new(body, 1024 * 1024)
                .collect()
                .await
                .map_err(|_| invalid_manifest())?
                .to_bytes();
            parse_manifest(
                status,
                parts
                    .headers
                    .get("docker-content-digest")
                    .and_then(|v| v.to_str().ok()),
                &bytes,
            )
        })
        .await
        .map_err(|_| GatewayError::new(Kind::Timeout, "Registry request timed out."))?
    }

    pub fn repository(&self) -> &str {
        &self.repository
    }
    pub fn tag(&self) -> &str {
        &self.tag
    }
    pub fn exact(&self) -> String {
        format!("{}:{}", self.repository, self.tag)
    }
}

fn invalid_manifest() -> GatewayError {
    GatewayError::new(
        Kind::Unexpected,
        "Could not verify the registry manifest. Check the destination.",
    )
}

fn parse_manifest(
    status: u16,
    header: Option<&str>,
    body: &[u8],
) -> Result<Option<(String, String)>, GatewayError> {
    let json: serde_json::Value = serde_json::from_slice(body).map_err(|_| invalid_manifest())?;
    if status == 404 {
        // A generic HTTP 404 (or an unsupported manifest format) is not evidence
        // that this tag is unoccupied.
        return match json["errors"].as_array().map(Vec::as_slice) {
            Some([error])
                if matches!(
                    error["code"].as_str(),
                    Some("NAME_UNKNOWN" | "MANIFEST_UNKNOWN")
                ) =>
            {
                Ok(None)
            }
            _ => Err(invalid_manifest()),
        };
    }
    let mut digest = String::with_capacity(7 + 64);
    digest.push_str("sha256:");
    for byte in Sha256::digest(body) {
        write!(digest, "{byte:02x}").expect("writing to a String cannot fail");
    }
    if header != Some(&digest) || json["schemaVersion"] != 2 {
        return Err(invalid_manifest());
    }
    let config = json["config"]["digest"]
        .as_str()
        .ok_or_else(invalid_manifest)?;
    Ok(Some((digest, config.into())))
}

/// A local alias never authorizes a registry operation. Accept familiar
/// repository paths or a destination in the supported registry scope.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalTag {
    pub(super) repository: String,
    pub(super) tag: String,
}

impl LocalTag {
    /// # Errors
    /// Requires a lowercase path and an explicit, case-sensitive tag.
    pub fn new(repository: &str, tag: &str) -> Result<Self, GatewayError> {
        let invalid = || {
            GatewayError::new(
                Kind::InvalidRequest,
                "Use a lowercase repository path or 127.0.0.1:port/path.",
            )
        };
        if !valid_tag(tag) {
            return Err(GatewayError::new(
                Kind::InvalidRequest,
                "Use 1–128 letters, digits, underscores, dots or hyphens. Start with a letter, digit or underscore.",
            ));
        }
        if repository.contains(':') {
            let (port, name) = repository
                .strip_prefix("127.0.0.1:")
                .and_then(|s| s.split_once('/'))
                .ok_or_else(invalid)?;
            let target = RegistryReference::new(port.parse().map_err(|_| invalid())?, name, tag)?;
            if repository != target.repository() {
                return Err(invalid());
            }
        } else if !valid_repository(repository)
            || repository.starts_with("docker.io/")
            || repository.starts_with("index.docker.io/")
            || repository.starts_with("library/") && repository.matches('/').count() == 1
        {
            // Docker shortens these aliases in inventory. Require the exact
            // familiar spelling so the reviewed tag can be verified verbatim.
            return Err(invalid());
        }
        Ok(Self {
            repository: repository.into(),
            tag: tag.into(),
        })
    }

    pub fn exact(&self) -> String {
        format!("{}:{}", self.repository, self.tag)
    }
}

pub fn valid_tag(tag: &str) -> bool {
    (1..=128).contains(&tag.len())
        && !tag.starts_with(['.', '-'])
        && tag
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.-".contains(&c))
}

pub fn valid_repository(name: &str) -> bool {
    let word = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
    name.len() <= 255
        && name.split('/').all(|part| {
            let mut rest = part;
            loop {
                let suffix = rest.trim_start_matches(word);
                if suffix == rest {
                    return false;
                }
                if suffix.is_empty() {
                    return true;
                }
                rest = if suffix.starts_with('-') {
                    suffix.trim_start_matches('-')
                } else if let Some(tail) = suffix
                    .strip_prefix("__")
                    .or_else(|| suffix.strip_prefix(['.', '_']))
                {
                    tail
                } else {
                    return false;
                };
            }
        })
}

pub fn denied() -> GatewayError {
    GatewayError::new(
        Kind::PermissionDenied,
        "Registry denied anonymous access. Sign-in is unsupported.",
    )
}

pub fn missing() -> GatewayError {
    GatewayError::new(
        Kind::NotFound,
        "Repository or tag not found. Browse the registry again.",
    )
}

fn invalid_response() -> GatewayError {
    GatewayError::new(
        Kind::Unexpected,
        "Expected a Distribution v2 catalog or tag list of at most 1 MiB.",
    )
}

#[derive(serde::Deserialize)]
struct Listing {
    repositories: Option<Vec<String>>,
    name: Option<String>,
    tags: Option<Vec<String>>,
}

/// # Errors
/// Returns only safe errors. Reject redirects, partial pages and malformed names.
pub async fn browse(
    port: NonZeroU16,
    repository: Option<&str>,
) -> Result<Vec<String>, GatewayError> {
    let path = match repository {
        Some(name) if valid_repository(name) => format!("{name}/tags/list"),
        Some(_) => return Err(invalid_response()),
        None => "_catalog".to_owned(),
    };
    let request = Request::get(format!("http://127.0.0.1:{port}/v2/{path}?n=500"))
        .body(Empty::<Bytes>::new())
        .map_err(|_| invalid_response())?;
    let listing: Listing = tokio::time::timeout(Duration::from_secs(8), async {
        let response = Client::builder(TokioExecutor::new())
            .build_http()
            .request(request)
            .await
            .map_err(|_| {
                GatewayError::new(
                    Kind::DaemonUnavailable,
                    "Cannot reach this loopback HTTP registry.",
                )
            })?;
        match response.status().as_u16() {
            200 => {}
            401 | 403 => return Err(denied()),
            404 => return Err(missing()),
            _ => return Err(invalid_response()),
        }
        if response.headers().contains_key("link") {
            return Err(too_many());
        }
        let bytes = Limited::new(response.into_body(), 1024 * 1024)
            .collect()
            .await
            .map_err(|_| invalid_response())?
            .to_bytes();
        serde_json::from_slice(&bytes).map_err(|_| invalid_response())
    })
    .await
    .map_err(|_| GatewayError::new(Kind::Timeout, "Registry request timed out."))??;
    let mut items = match repository {
        Some(name) if listing.name.as_deref() == Some(name) => listing.tags.unwrap_or_default(),
        Some(_) => return Err(invalid_response()),
        None => listing.repositories.ok_or_else(invalid_response)?,
    };
    if items.len() > 500 {
        return Err(too_many());
    }
    let valid = if repository.is_some() {
        valid_tag
    } else {
        valid_repository
    };
    if !items.iter().all(|s| valid(s)) {
        return Err(invalid_response());
    }
    items.sort();
    items.dedup();
    Ok(items)
}

fn too_many() -> GatewayError {
    GatewayError::new(
        Kind::InvalidRequest,
        "Only single-page registry lists up to 500 items are supported.",
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn push_preflight_rejects_anonymous_challenge_without_leaking_details() {
        use std::{
            io::{Read, Write},
            net::TcpListener,
        };
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = NonZeroU16::new(listener.local_addr().unwrap().port()).unwrap();
        let server = std::thread::spawn(move || {
            let (mut client, _) = listener.accept().unwrap();
            let mut bytes = [0; 4096];
            let count = client.read(&mut bytes).unwrap();
            let request = String::from_utf8_lossy(&bytes[..count]);
            assert!(request.starts_with("GET /v2/team/demo/manifests/V1 HTTP/1.1"));
            assert!(!request.to_lowercase().contains("authorization:"));
            client.write_all(b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"private-test\"\r\nContent-Length: 12\r\n\r\nprivate-test").unwrap();
        });
        let target = RegistryReference::new(port, "team/demo", "V1").unwrap();
        let error = target.manifest().await.unwrap_err();
        assert_eq!(error.kind, Kind::PermissionDenied);
        assert!(!format!("{error:?}").contains("private-test"));
        server.join().unwrap();
    }

    #[test]
    fn push_requires_canonical_loopback_alias_and_verified_manifest() {
        for tag in [
            "local:v1",
            "localhost:5000/demo:v1",
            "127.0.0.1:05000/demo:v1",
            "127.0.0.1:5000/demo",
            "127.0.0.1:5000/demo:v1?bad",
        ] {
            assert!(RegistryReference::from_local_tag(tag).is_none());
        }
        assert!(RegistryReference::from_local_tag("127.0.0.1:5000/team/demo:V1").is_some());
        assert!(parse_manifest(404, None, b"{}").is_err());
        assert_eq!(
            parse_manifest(404, None, br#"{"errors":[{"code":"MANIFEST_UNKNOWN"}]}"#).unwrap(),
            None
        );
        let bytes = br#"{"schemaVersion":2,"config":{"digest":"sha256:abc"}}"#;
        let digest = "sha256:630bd41428b0d1ede77fff1b3cb8ff18ebc82fec62ee7b46b38c94ea761a5213";
        assert!(parse_manifest(200, Some("sha256:bad"), bytes).is_err());
        assert_eq!(
            parse_manifest(200, Some(digest), bytes).unwrap(),
            Some((digest.into(), "sha256:abc".into()))
        );
    }

    #[test]
    fn local_aliases_require_an_exact_name_and_tag() {
        for name in [
            "",
            " ",
            "Camel",
            "team//app",
            "../app",
            "repo:tag",
            "repo@digest",
            "user:secret@host/app",
            "127.0.0.1:0/app",
            "127.0.0.1:05000/app",
            "docker.io/library/app",
            "library/app",
            &"a".repeat(256),
        ] {
            assert!(LocalTag::new(name, "v1").is_err(), "{name}");
        }
        for tag in [
            "",
            "v 2",
            ".foo",
            "-v1",
            "v1:latest",
            "a/b",
            &"a".repeat(129),
        ] {
            assert!(LocalTag::new("app", tag).is_err());
        }
        for name in ["app", "team/app", "127.0.0.1:5000/team/app"] {
            assert_eq!(
                LocalTag::new(name, "RC_1").unwrap().exact(),
                format!("{name}:RC_1")
            );
        }
    }

    #[test]
    fn exact_references_only() {
        let port = NonZeroU16::new(5000).unwrap();
        for name in [
            "",
            "a/",
            "a//b",
            "../x",
            "user:pass@host",
            "a__-b",
            "foo:bar",
            "a?b",
            "A",
        ] {
            assert!(RegistryReference::new(port, name, "ok").is_err());
        }
        for tag in ["", "-x", ".x", "x/y", "x?y", "@sha256", &"x".repeat(129)] {
            assert!(RegistryReference::new(port, "repo", tag).is_err());
        }
        assert_eq!(
            RegistryReference::new(port, "a__b/c.d--e", "Dev_2")
                .unwrap()
                .exact(),
            "127.0.0.1:5000/a__b/c.d--e:Dev_2"
        );
    }
}
