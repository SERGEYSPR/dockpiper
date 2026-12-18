//! An explicit allowlist frozen before confirmation. Never walk a directory.
use super::registry::LocalTag;
use globset::{Glob, GlobSet, GlobSetBuilder};
use rustix::fs::{CWD, Mode, OFlags, ResolveFlags, openat2};
use std::{fmt, fmt::Write, fs::File, io::Read, os::unix::fs::MetadataExt, path::Path};

const LIMIT: usize = 16 * 1024 * 1024;
const INVALID: &str =
    "Use regular, single-link files inside the context. Links and mounted subtrees are blocked.";
const IGNORE: &str = "Check your ignore files. Only simple paths and * or ** globs are supported.";
const LARGE: &str =
    "Limit the Dockerfile and each ignore file to 64 KiB, and the total context to 16 MiB.";

pub enum Output {
    Text(String),
    Truncated,
}

pub struct Request {
    pub(super) tag: String,
    pub(super) platform: String,
    pub(super) archive: Vec<u8>,
}

impl fmt::Debug for Request {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Reviewed build")
    }
}

fn read(
    root: &File,
    name: &str,
    limit: usize,
    optional: bool,
) -> Result<(Vec<u8>, u32), &'static str> {
    let fd = match openat2(
        root,
        name,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::CLOEXEC | OFlags::NOCTTY,
        Mode::empty(),
        ResolveFlags::NO_SYMLINKS | ResolveFlags::BENEATH | ResolveFlags::NO_XDEV,
    ) {
        Ok(fd) => fd,
        Err(rustix::io::Errno::NOENT) if optional => return Ok((vec![], 0)),
        Err(_) => return Err(INVALID),
    };
    let file = File::from(fd);
    let meta = file.metadata().map_err(|_| INVALID)?;
    if !meta.is_file() || meta.nlink() != 1 {
        return Err(INVALID);
    }
    let mut bytes = Vec::new();
    file.take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| INVALID)?;
    if bytes.len() > limit {
        return Err(LARGE);
    }
    Ok((bytes, meta.mode() & 0o777))
}

fn exclusions(root: &File) -> Result<GlobSet, &'static str> {
    let mut set = GlobSetBuilder::new();
    for file in [".dockerignore", "Dockerfile.dockerignore"] {
        let (bytes, _) = read(root, file, 65536, true)?;
        for line in std::str::from_utf8(&bytes)
            .map_err(|_| IGNORE)?
            .trim_start_matches('\u{feff}')
            .lines()
        {
            let rule = line.trim();
            if rule.is_empty() || rule.starts_with('#') || rule == "." {
                continue;
            }
            let rule = rule.trim_matches('/');
            if rule.is_empty()
                || rule.split('/').any(|p| matches!(p, "" | "." | ".."))
                || rule.contains(['!', '?', '[', ']', '{', '}', '\\', '\0'])
            {
                return Err(IGNORE);
            }
            set.add(Glob::new(rule).map_err(|_| IGNORE)?);
        }
    }
    set.build().map_err(|_| IGNORE)
}

fn allowed(name: &str, ignored: &GlobSet) -> bool {
    name.len() <= 255
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"/._- ".contains(&b))
        && name.split('/').all(|part| {
            let lower = part.to_ascii_lowercase();
            !part.is_empty()
                && part.trim() == part
                && !part.starts_with('.')
                && ![".pem", ".key", ".p12", ".pfx", ".dockerignore", ".env"]
                    .iter()
                    .any(|suffix| lower.ends_with(suffix))
                && !["id_rsa", "id_ed25519", "credentials", "secret"]
                    .iter()
                    .any(|s| lower.contains(s))
        })
        && !Path::new(name).ancestors().any(|p| ignored.is_match(p))
}

impl Request {
    pub fn tag(&self) -> &str {
        &self.tag
    }
    pub fn platform(&self) -> &str {
        &self.platform
    }

    /// # Errors
    /// Rejects unreadable, unsafe or excluded entries and unsupported ignore syntax.
    pub fn prepare(
        folder: &str,
        files: &str,
        tag: &str,
        platform: &str,
    ) -> Result<(Self, String), &'static str> {
        let (repo, version) = tag
            .rsplit_once(':')
            .ok_or("Include an explicit tag, such as demo:dev.")?;
        LocalTag::new(repo, version)
            .map_err(|_| "Use a valid local repository and explicit tag.")?;
        if !Path::new(folder).is_absolute() || folder.chars().any(char::is_control) {
            return Err("Choose an absolute local folder path.");
        }
        let root = File::from(
            openat2(
                CWD,
                folder,
                OFlags::DIRECTORY | OFlags::CLOEXEC | OFlags::RDONLY,
                Mode::empty(),
                ResolveFlags::NO_SYMLINKS,
            )
            .map_err(|_| "Cannot open this folder. Choose a readable folder without links.")?,
        );
        let ignored = exclusions(&root)?;
        let mut names = vec!["Dockerfile"];
        for name in files.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if names.len() >= 128 || names.contains(&name) {
                return Err("List up to 127 extra files once each. Dockerfile is always included.");
            }
            if !allowed(name, &ignored) {
                return Err(
                    "Excluded or unsafe file. Check ignore rules, hidden files, keys and relative paths.",
                );
            }
            names.push(name);
        }
        let mut review = format!("{tag}   ·   {platform}\n{folder}\n\nFiles sent to the Engine\n");
        let mut archive = tar::Builder::new(Vec::new());
        let mut remaining = LIMIT;
        let mut recipe = String::new();
        for name in names {
            let dockerfile = name == "Dockerfile";
            let (bytes, mode) = read(
                &root,
                name,
                if dockerfile { 65536 } else { remaining },
                false,
            )?;
            remaining -= bytes.len();
            if dockerfile {
                recipe = String::from_utf8(bytes.clone()).map_err(|_| "Use a UTF-8 Dockerfile.")?;
                if recipe.trim().is_empty() || recipe.contains('\0') {
                    return Err("Use a nonempty plain text Dockerfile.");
                }
            }
            writeln!(review, "{name}   ·   {} bytes", bytes.len()).unwrap();
            let mut header = tar::Header::new_gnu();
            header.set_mode(mode);
            header.set_size(bytes.len() as u64);
            archive
                .append_data(&mut header, name, bytes.as_slice())
                .map_err(|_| INVALID)?;
        }
        write!(review, "\nDockerfile\n{recipe}").unwrap();
        Ok((
            Self {
                tag: tag.to_owned(),
                platform: platform.to_owned(),
                archive: archive.into_inner().map_err(|_| INVALID)?,
            },
            review,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs, os::unix::fs::symlink};
    #[test]
    fn only_selected_snapshot_is_archived() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        fs::write(root.join("Dockerfile"), "FROM scratch\nCOPY . /").unwrap();
        fs::write(root.join("data"), "before").unwrap();
        fs::write(root.join("other"), "private").unwrap();
        fs::write(root.join(".dockerignore"), "*.tmp\ncache/\n").unwrap();
        fs::write(root.join("Dockerfile.dockerignore"), "other").unwrap();
        symlink(root, root.join("link")).unwrap();
        fs::hard_link(root.join("other"), root.join("alias")).unwrap();
        let prepare =
            |s: &str| Request::prepare(root.to_str().unwrap(), s, "demo:dev", "linux/amd64");
        for name in [
            "other",
            "alias",
            "link/data",
            "../data",
            "/data",
            ".env",
            "key.pem",
            "data,data",
            "a.tmp",
            "cache/data",
        ] {
            assert!(prepare(name).is_err(), "{name}");
        }
        let (r, review) = prepare("data").unwrap();
        assert!(review.contains("COPY . /"));
        fs::write(root.join("data"), "after").unwrap();
        let mut archive = tar::Archive::new(&r.archive[..]);
        let contents: Vec<_> = archive
            .entries()
            .unwrap()
            .map(|e| {
                let mut e = e.unwrap();
                let mut text = String::new();
                e.read_to_string(&mut text).unwrap();
                (e.path().unwrap().into_owned(), text)
            })
            .collect();
        assert_eq!(contents.len(), 2);
        assert_eq!(contents[1], ("data".into(), "before".into()));
        fs::write(root.join(".dockerignore"), "!other").unwrap();
        assert!(prepare("").is_err());
    }
}
