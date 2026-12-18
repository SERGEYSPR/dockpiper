//! One request at a time over Docker attach. Lines frame metadata and
//! lengths, never file contents. A broken frame ends the session.
use super::{Entry, Kind, Operation, Response};
use std::{io, time::Duration};
use tokio::io::{AsyncBufRead, AsyncBufReadExt, AsyncReadExt, AsyncWriteExt};

const PREVIEW: u64 = 64 * 1024;
const INVALID: io::ErrorKind = io::ErrorKind::InvalidData;

pub(super) fn command(path: &str, operation: &Operation) -> Option<String> {
    let op = match operation {
        Operation::List => 'L',
        Operation::Preview => 'P',
        Operation::Download(_) => 'D',
    };
    if !(valid(path) || path.is_empty() && op == 'L') {
        return None;
    }
    Some(format!("{op}{path}\n"))
}

fn valid(path: &str) -> bool {
    path.len() < 4096
        && !path.chars().any(char::is_control)
        && path
            .split('/')
            .all(|part| !matches!(part, "" | "." | "..") && part.len() <= 255)
}

async fn line(input: &mut (impl AsyncBufRead + Unpin)) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    input.take(512).read_until(b'\n', &mut bytes).await?;
    if bytes.pop() != Some(b'\n') {
        return Err(INVALID.into());
    }
    Ok(bytes)
}

fn entry(parent: &str, data: &[u8]) -> Option<Entry> {
    let mut fields = std::str::from_utf8(data).ok()?.splitn(5, ' ');
    let kind = match fields.next()? {
        "d" => Kind::Directory,
        "f" => Kind::File,
        "x" => Kind::Other,
        _ => return None,
    };
    let mode = u32::from_str_radix(fields.next()?, 8).ok()?;
    let size = fields.next()?.parse().ok()?;
    let modified = fields.next()?.parse().ok()?;
    let name = fields.next()?;
    if name.contains('/') {
        return None;
    }
    let path = if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}/{name}")
    };
    valid(&path).then_some(Entry {
        path,
        kind,
        mode,
        modified,
        size,
    })
}

async fn listing(input: &mut (impl AsyncBufRead + Unpin), parent: &str) -> io::Result<Response> {
    let mut entries = Vec::new();
    let mut partial = false;
    for _ in 0..=50_000 {
        let data = line(input).await?;
        match data.as_slice() {
            b"!" => return Ok(Response::Unavailable),
            b"." | b"+" => {
                entries.sort_unstable_by(|a: &Entry, b| {
                    (a.kind != Kind::Directory, &a.path).cmp(&(b.kind != Kind::Directory, &b.path))
                });
                return Ok(Response::Directory {
                    entries,
                    partial: partial || data == b"+",
                });
            }
            _ => {
                if let Some(item) = entry(parent, &data) {
                    entries.push(item);
                } else {
                    partial = true;
                }
            }
        }
    }
    Err(INVALID.into())
}

pub(super) async fn receive(
    input: &mut (impl AsyncBufRead + Unpin),
    path: &str,
    operation: Operation,
) -> io::Result<Response> {
    if matches!(operation, Operation::List) {
        return tokio::time::timeout(Duration::from_secs(30), listing(input, path)).await?;
    }
    let header = tokio::time::timeout(Duration::from_secs(30), line(input)).await??;
    match header.as_slice() {
        b"!" => return Ok(Response::Unavailable),
        b">" => return Ok(Response::TooLarge),
        _ => {}
    }
    let size: u64 = std::str::from_utf8(&header)
        .ok()
        .and_then(|s| s.strip_prefix('F'))
        .and_then(|s| s.parse().ok())
        .ok_or(INVALID)?;
    let result = match operation {
        Operation::Download(mut file) => {
            let mut reader = input.take(size);
            let mut buffer = vec![0; 64 * 1024];
            while reader.limit() > 0 {
                let n = tokio::time::timeout(Duration::from_secs(30), reader.read(&mut buffer))
                    .await??;
                if n == 0 {
                    return Err(io::ErrorKind::UnexpectedEof.into());
                }
                file.write_all(&buffer[..n]).await?;
            }
            file.flush().await?;
            file.sync_all().await?;
            Response::Downloaded
        }
        Operation::Preview if size <= PREVIEW => {
            let mut bytes = vec![0; usize::try_from(size).map_err(|_| INVALID)?];
            tokio::time::timeout(Duration::from_secs(30), input.read_exact(&mut bytes)).await??;
            super::super::archive::text(&bytes)
                .map_or(Response::Binary, |s| Response::Text(s.to_owned()))
        }
        _ => return Err(INVALID.into()),
    };
    if tokio::time::timeout(Duration::from_secs(30), line(input)).await?? != b"." {
        return Err(INVALID.into());
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restricts_requests_to_safe_relative_paths() {
        assert_eq!(command("", &Operation::List).as_deref(), Some("L\n"));
        assert_eq!(
            command("base/a b", &Operation::Preview).as_deref(),
            Some("Pbase/a b\n")
        );
        for path in [
            "",
            "/etc/passwd",
            "a//b",
            "../reader",
            "x/./y",
            "x\nLbase",
            "x\0y",
        ] {
            assert!(command(path, &Operation::Preview).is_none());
        }
    }

    #[tokio::test]
    async fn listing_is_metadata_only_and_rejects_bad_names() {
        let mut input = &b"f 600 68719476736 1 data file\nd 700 4096 2 folder\nx 777 5 1 link\nf 600 3 2 ../bad\nf 600 3 2 \xff\n.\n"[..];
        let Response::Directory { entries, partial } =
            receive(&mut input, "base", Operation::List).await.unwrap()
        else {
            panic!()
        };
        assert!(partial);
        assert_eq!(entries.len(), 3);
        assert_eq!(entries[0].kind, Kind::Directory);
        assert_eq!(entries[1].size, 64 * 1024 * 1024 * 1024);
        assert_eq!(entries[1].path, "base/data file");
        assert_eq!(entries[2].kind, Kind::Other);
    }

    #[tokio::test]
    async fn framed_reads_handle_binary_and_truncated_files() {
        let mut input = &b"F4\na\0b\n.\nF3\nhi\n.\n>\nF0\n.\n"[..];
        assert!(matches!(
            receive(&mut input, "file", Operation::Preview).await,
            Ok(Response::Binary)
        ));
        assert!(
            matches!(receive(&mut input,"file",Operation::Preview).await,Ok(Response::Text(t)) if t == "hi\n")
        );
        assert!(matches!(
            receive(&mut input, "file", Operation::Preview).await,
            Ok(Response::TooLarge)
        ));
        assert!(
            matches!(receive(&mut input,"file",Operation::Preview).await,Ok(Response::Text(t)) if t.is_empty())
        );
        for mut input in [&b"F4\nabc"[..], b"F3\nabc", b"F1\na!\n", b"F65537\n"] {
            assert!(
                receive(&mut input, "file", Operation::Preview)
                    .await
                    .is_err()
            );
        }
    }

    #[tokio::test]
    async fn download_preserves_arbitrary_bytes_and_requires_end_marker() {
        let target = tempfile::NamedTempFile::new().unwrap();
        let download = || Operation::Download(tokio::fs::File::from_std(target.reopen().unwrap()));
        let mut input = &b"F5\n\xff\0.\n!.\nF6\nshort"[..];
        assert!(matches!(
            receive(&mut input, "file", download()).await,
            Ok(Response::Downloaded)
        ));
        assert_eq!(std::fs::read(target.path()).unwrap(), b"\xff\0.\n!");
        assert!(receive(&mut input, "file", download()).await.is_err());
    }
}
