//! Bounded Engine archive snapshots. Never unpack Engine paths on the host.
use crate::domain::{GatewayError, GatewayErrorKind};
use bollard::{Docker, query_parameters::DownloadFromContainerOptionsBuilder};
use futures_util::StreamExt;
use std::{collections::BTreeSet, io, sync::Arc};

pub(super) const LIMIT: usize = 32 * 1024 * 1024;
const FILE_LIMIT: u64 = 16 * 1024 * 1024;
pub(super) const ENTRIES: usize = 4096;

pub struct Item {
    pub path: String,
    pub data: Option<Arc<[u8]>>,
}

pub struct Snapshot(pub Vec<Item>);

fn invalid() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::InvalidRequest,
        "Unsafe or unsupported archive. Only ordinary files and directories with safe UTF-8 paths are supported. Links are rejected.",
    )
}

fn large() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::InvalidRequest,
        "Snapshot limit exceeded (32 MiB archive, 16 MiB per file, 4,096 entries).",
    )
}

pub(super) async fn download(
    docker: &Docker,
    id: &str,
    path: &str,
) -> Result<Vec<u8>, GatewayError> {
    let request = DownloadFromContainerOptionsBuilder::default()
        .path(path)
        .build();
    let mut stream = docker.download_from_container(id, Some(request));
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|_| {
            GatewayError::new(
                GatewayErrorKind::PermissionDenied,
                "Docker could not read this archive. Check permissions and read-only mount support.",
            )
        })?;
        if chunk.len() > LIMIT - bytes.len() {
            return Err(large());
        }
        bytes.extend_from_slice(&chunk);
    }
    Ok(bytes)
}

pub(super) fn valid(path: &str) -> bool {
    path.len() <= 4096
        && !path.contains(['\\', ':'])
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && part.len() <= 255)
}

impl Snapshot {
    pub(super) fn parse(bytes: &[u8], root: &str) -> Result<Self, GatewayError> {
        if bytes.len() > LIMIT {
            return Err(large());
        }
        let mut archive = tar::Archive::new(bytes);
        let mut dirs = BTreeSet::new();
        let mut seen = BTreeSet::new();
        let mut items = Vec::new();
        let mut end = 0;
        // Raw entries reject PAX overrides, GNU extensions and sparse files.
        for entry in archive.entries().map_err(|_| invalid())?.raw(true) {
            let entry = entry.map_err(|_| invalid())?;
            if items.len() >= ENTRIES {
                return Err(large());
            }
            let kind = entry.header().entry_type();
            let raw = entry.path_bytes();
            let path = std::str::from_utf8(&raw).map_err(|_| invalid())?;
            let directory = kind.is_dir();
            let path = if directory {
                path.strip_suffix('/').unwrap_or(path)
            } else {
                path
            };
            if !valid(path)
                || !seen.insert(path.to_owned())
                || (!directory && !kind.is_file())
                || (directory && entry.size() != 0)
            {
                return Err(invalid());
            }
            if entry.size() > FILE_LIMIT {
                return Err(large());
            }
            let start = usize::try_from(entry.raw_file_position()).map_err(|_| invalid())?;
            let size = usize::try_from(entry.size()).map_err(|_| large())?;
            let body = bytes.get(start..start + size).ok_or_else(invalid)?;
            end = start + size.next_multiple_of(512);
            if seen.len() == 1 {
                if path != root || !directory {
                    return Err(invalid());
                }
                dirs.insert(path.to_owned());
                continue;
            }
            let (parent, _) = path.rsplit_once('/').ok_or_else(invalid)?;
            if !dirs.contains(parent) {
                return Err(invalid());
            }
            if directory {
                dirs.insert(path.to_owned());
            }
            let path = path
                .strip_prefix(root)
                .and_then(|p| p.strip_prefix('/'))
                .ok_or_else(invalid)?;
            items.push(Item {
                path: path.to_owned(),
                data: (!directory).then(|| Arc::from(body)),
            });
        }
        if end == 0
            || bytes.len() < end + 1024
            || !bytes.len().is_multiple_of(512)
            || bytes[end..].iter().any(|b| *b != 0)
        {
            return Err(invalid());
        }
        Ok(Self(items))
    }

    /// Write only validated relative names and contents, stripping owner and mode metadata.
    /// # Errors
    /// Returns any archive or output write failure.
    pub fn export(&self, out: impl io::Write) -> io::Result<()> {
        let mut tar = tar::Builder::new(out);
        for item in &self.0 {
            let mut header = tar::Header::new_gnu();
            let data = item.data.as_deref().unwrap_or_default();
            if item.data.is_none() {
                header.set_entry_type(tar::EntryType::Directory);
                header.set_mode(0o700);
            } else {
                header.set_mode(0o600);
            }
            header.set_size(data.len() as u64);
            tar.append_data(&mut header, &item.path, data)?;
        }
        tar.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tar::{EntryType, Header};

    fn fixture(name: &str, kind: EntryType, size: u64) -> Vec<u8> {
        let mut bytes = Vec::new();
        for (path, kind, n) in [("root/", EntryType::Directory, 0), (name, kind, size)] {
            let mut h = Header::new_gnu();
            h.as_mut_bytes()[..path.len()].copy_from_slice(path.as_bytes());
            h.set_entry_type(kind);
            h.set_size(n);
            h.set_cksum();
            bytes.extend_from_slice(h.as_bytes());
        }
        bytes.extend_from_slice(b"ok");
        bytes.resize(2560, 0);
        bytes
    }

    #[test]
    fn rejects_escape_links_special_files_and_unbounded_input() {
        for path in [
            "root/../escape",
            "/etc/passwd",
            "root//absolute",
            "root/./name",
            "root/\\name",
            "root/other/file",
            "root/fi\nle",
            "other/name",
        ] {
            assert!(
                Snapshot::parse(&fixture(path, EntryType::Regular, 2), "root").is_err(),
                "{path}"
            );
        }
        for kind in [
            EntryType::Symlink,
            EntryType::Link,
            EntryType::Fifo,
            EntryType::Char,
            EntryType::GNUSparse,
            EntryType::XHeader,
        ] {
            assert!(Snapshot::parse(&fixture("root/file", kind, 0), "root").is_err());
        }
        assert!(
            Snapshot::parse(
                &fixture("root/large", EntryType::Regular, FILE_LIMIT + 1),
                "root"
            )
            .is_err()
        );
        let mut bytes = fixture("root/item", EntryType::Regular, 2);
        bytes.truncate(2048);
        assert!(Snapshot::parse(&bytes, "root").is_err());
    }

    #[test]
    fn rebuilds_relative_export_from_snapshot() {
        let input = fixture("root/item", EntryType::Regular, 2);
        let snapshot = Snapshot::parse(&input, "root").unwrap();
        let mut bytes = Vec::new();
        snapshot.export(&mut bytes).unwrap();
        let mut output = tar::Archive::new(&bytes[..]);
        let mut entries = output.entries().unwrap();
        let mut item = entries.next().unwrap().unwrap();
        assert_eq!(&*item.path_bytes(), b"item");
        let mut body = Vec::new();
        io::Read::read_to_end(&mut item, &mut body).unwrap();
        assert_eq!(body, b"ok");
        assert!(entries.next().is_none());
    }
}
