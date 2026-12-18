//! Inspect only the requested item or its immediate children. No extraction.
use super::archive::{ENTRIES, LIMIT, valid};
use crate::domain::{ContainerId, GatewayError, GatewayErrorKind};
use bollard::{Docker, errors::Error, query_parameters::DownloadFromContainerOptionsBuilder};
use futures_util::StreamExt;
use std::collections::BTreeMap;

const PREVIEW: u64 = 64 * 1024;
const ROWS: usize = 512;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Directory,
    File(u64),
    Link,
    Special,
}

pub enum Contents {
    Directory {
        children: BTreeMap<String, Kind>,
        partial: bool,
    },
    Text(String),
}

fn invalid() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::InvalidRequest,
        "Unsafe, incomplete or unsupported archive. Try a more specific path.",
    )
}

fn oversized() -> GatewayError {
    GatewayError::new(
        GatewayErrorKind::InvalidRequest,
        "Preview unavailable above 64 KiB.",
    )
}

fn failure(error: &Error) -> GatewayError {
    match error {
        Error::DockerResponseServerError {
            status_code: 404, ..
        } => GatewayError::new(GatewayErrorKind::NotFound, "Path or container not found."),
        Error::DockerResponseServerError {
            status_code: 401 | 403,
            ..
        } => GatewayError::new(
            GatewayErrorKind::PermissionDenied,
            "Access denied by Docker.",
        ),
        _ => GatewayError::new(
            GatewayErrorKind::StreamInterrupted,
            "Docker could not read this path. Check access permissions and the Engine connection.",
        ),
    }
}

fn root(path: &str) -> Result<&str, GatewayError> {
    if path == "/" {
        return Ok("/");
    }
    if let Some(relative) = path
        .strip_prefix('/')
        .filter(|p| valid(p) && path.len() <= 4096)
    {
        return Ok(relative.rsplit('/').next().unwrap_or_default());
    }
    Err(GatewayError::new(
        GatewayErrorKind::InvalidRequest,
        "Enter an absolute Linux path without empty, dot or parent segments, backslashes, colons or control characters.",
    ))
}

pub(super) async fn read(
    docker: &Docker,
    id: &ContainerId,
    path: &str,
) -> Result<Contents, GatewayError> {
    let name = root(path)?;
    let request = DownloadFromContainerOptionsBuilder::default()
        .path(path)
        .build();
    let mut stream = docker.download_from_container(id.as_str(), Some(request));
    let mut bytes = Vec::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(|e| failure(&e))?;
        let n = chunk.len().min(LIMIT - bytes.len());
        let first = bytes.len() < 512;
        bytes.extend_from_slice(&chunk[..n]);
        // Stop large file downloads as soon as the first header arrives.
        if first && bytes.len() >= 512 {
            let header = tar::Header::from_byte_slice(&bytes[..512]);
            if header.entry_type().is_file() && header.size().is_ok_and(|s| s > PREVIEW) {
                return Err(oversized());
            }
        }
        if n < chunk.len() {
            return parse(&bytes, name, true);
        }
    }
    parse(&bytes, name, false)
}

fn parse(bytes: &[u8], name: &str, truncated: bool) -> Result<Contents, GatewayError> {
    let mut archive = tar::Archive::new(bytes);
    let mut entries = archive.entries().map_err(|_| invalid())?.raw(true);
    let first = entries.next().ok_or_else(invalid)?.map_err(|_| invalid())?;
    let kind = first.header().entry_type();
    let raw = first.path_bytes();
    let path = std::str::from_utf8(&raw).map_err(|_| invalid())?;
    if path != name && !(kind.is_dir() && path.strip_suffix('/') == Some(name)) {
        return Err(invalid());
    }
    if kind.is_file() {
        if first.size() > PREVIEW {
            return Err(oversized());
        }
        let size = usize::try_from(first.size()).map_err(|_| oversized())?;
        check_end(bytes, 512 + size.next_multiple_of(512))?;
        return std::str::from_utf8(&bytes[512..512 + size])
            .ok()
            .filter(|s| {
                !s.chars()
                    .any(|c| c.is_control() && !matches!(c, '\n' | '\r' | '\t'))
            })
            .map(|s| Contents::Text(s.to_owned()))
            .ok_or_else(|| {
                GatewayError::new(
                    GatewayErrorKind::InvalidRequest,
                    "Binary file. Only UTF-8 text can be previewed.",
                )
            });
    }
    if !kind.is_dir() || first.size() != 0 {
        return Err(GatewayError::new(
            GatewayErrorKind::InvalidRequest,
            "Links and special files cannot be opened.",
        ));
    }
    let prefix = if name == "/" {
        "/".to_owned()
    } else {
        format!("{name}/")
    };
    let mut children = BTreeMap::new();
    let mut end = 512;
    let mut partial = truncated;
    for (index, entry) in entries.enumerate() {
        if index >= ENTRIES - 1 || children.len() >= ROWS {
            partial = true;
            break;
        }
        let entry = entry.map_err(|_| invalid())?;
        let kind = entry.header().entry_type();
        let kind = if kind.is_file() {
            Kind::File(entry.size())
        } else if kind.is_dir() && entry.size() == 0 {
            Kind::Directory
        } else if kind.is_symlink() || kind.is_hard_link() {
            Kind::Link
        } else if kind.is_fifo() || kind.is_character_special() || kind.is_block_special() {
            Kind::Special
        } else {
            return Err(invalid());
        };
        let raw = entry.path_bytes();
        let path = std::str::from_utf8(&raw).map_err(|_| invalid())?;
        let path = path.strip_prefix(&prefix).ok_or_else(invalid)?;
        let path = if kind == Kind::Directory {
            path.strip_suffix('/').unwrap_or(path)
        } else {
            path
        };
        if !valid(path) || (!path.contains('/') && children.insert(path.to_owned(), kind).is_some())
        {
            return Err(invalid());
        }
        if entry.size() > LIMIT as u64 && truncated {
            break;
        }
        let size = usize::try_from(entry.size())
            .ok()
            .filter(|s| *s <= LIMIT)
            .ok_or_else(invalid)?;
        end += 512 + size.next_multiple_of(512);
        if truncated && end + 512 > bytes.len() {
            break;
        }
        if end > bytes.len() {
            return Err(invalid());
        }
    }
    if !partial {
        check_end(bytes, end)?;
    }
    Ok(Contents::Directory { children, partial })
}

fn check_end(bytes: &[u8], end: usize) -> Result<(), GatewayError> {
    if bytes.len() < end + 1024
        || !bytes.len().is_multiple_of(512)
        || bytes[end..].iter().any(|b| *b != 0)
    {
        return Err(invalid());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tar::{EntryType, Header};

    fn fixture(entries: &[(&str, EntryType, &[u8])]) -> Vec<u8> {
        let mut bytes = Vec::new();
        for &(name, kind, data) in entries {
            let mut h = Header::new_gnu();
            h.as_mut_bytes()[..name.len()].copy_from_slice(name.as_bytes());
            h.set_entry_type(kind);
            h.set_size(data.len() as u64);
            h.set_cksum();
            bytes.extend_from_slice(h.as_bytes());
            bytes.extend_from_slice(data);
            bytes.resize(bytes.len().next_multiple_of(512), 0);
        }
        bytes.resize(bytes.len() + 1024, 0);
        bytes
    }

    #[test]
    fn only_direct_children_are_listed_and_links_are_inert() {
        let bytes = fixture(&[
            ("/", EntryType::Directory, b""),
            ("/bin/", EntryType::Directory, b""),
            ("/bin/tool", EntryType::Regular, b"abc"),
            ("/sh", EntryType::Symlink, b""),
        ]);
        let Contents::Directory { children, partial } = parse(&bytes, "/", false).unwrap() else {
            panic!()
        };
        assert!(!partial);
        assert_eq!(
            children,
            BTreeMap::from([("bin".into(), Kind::Directory), ("sh".into(), Kind::Link)])
        );
        assert!(matches!(
            parse(&bytes[..1024], "/", true),
            Ok(Contents::Directory { partial: true, .. })
        ));
        assert!(parse(&bytes[..1024], "/", false).is_err());
        assert!(parse(&fixture(&[("sh", EntryType::Symlink, b"")]), "sh", false).is_err());
    }

    #[test]
    fn requires_absolute_path_and_matching_archive_root() {
        assert_eq!(root("/").unwrap(), "/");
        assert_eq!(root("/bin/sh").unwrap(), "sh");
        for bad in [
            "", "bin", "/bin/", "//bin", "/../etc", "/./etc", "/x\\y", "/x\ny",
        ] {
            assert!(root(bad).is_err());
        }
        for bad in ["bin/../x", "/bin/x", "other/x", "bin//x"] {
            let bytes = fixture(&[
                ("bin/", EntryType::Directory, b""),
                (bad, EntryType::Regular, b""),
            ]);
            assert!(parse(&bytes, "bin", false).is_err());
        }
        let bytes = fixture(&[("secret", EntryType::Regular, b"private")]);
        assert!(parse(&bytes, "public", false).is_err());
    }

    #[test]
    fn preview_requires_complete_small_utf8_text() {
        let text = vec![b'a'; 65536];
        let bytes = fixture(&[("file", EntryType::Regular, &text)]);
        assert!(matches!(parse(&bytes,"file",false),Ok(Contents::Text(s)) if s.as_bytes()==text));
        assert!(parse(&bytes[..65536], "file", false).is_err());
        for body in [&[0xff][..], b"hi\0", b"\x1b[0m", &vec![b'b'; 65537]] {
            assert!(
                parse(
                    &fixture(&[("file", EntryType::Regular, body)]),
                    "file",
                    false
                )
                .is_err()
            );
        }
    }
}
