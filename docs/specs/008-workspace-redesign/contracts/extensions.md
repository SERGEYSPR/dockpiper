# Release extension contract

The [requirements](../extensions.md) apply after WR-T035. Each implementation
records its focused checks with its task. Preserve every existing exact-target,
non-forced removal contract and treat the active connection generation as part
of all identities. Do not start a mutation on stale data or silently retry it.
Show partial outcomes, refresh affected categories and cancel obsolete readers.

| Tasks | Behavioral boundary |
| --- | --- |
| 036–038 | Bound visible-row sampling to four concurrent requests, one outstanding per container, with at least two seconds between polls per ID. Keep selected inspection independent. Bulk selection intersects visible eligible IDs. Review the exact list before submission. Never bulk delete. |
| 039–040 | Show source and truncation, require explicit local selection and prevent unintended overwrite. Never interpret Compose labels as permission to open paths. No interpolation or execution. |
| 041–043 | Support a declared registry scope. Pull an exact reference. Never silently replace an existing tag. Push only after separate source ID and destination review. Use trusted transport and keep any credentials out of evidence and logs. Test writes only against an isolated registry. |
| 044–046 | Use structured Engine payloads, validate bindings, paths, names and inputs. Show a redacted preview. Create once, track the returned ID and recover from failed start against that ID. Do not launch shell previews. |
| 047–048 | Track app-originated builds by unique attempt using actual Engine output. Label the coverage. Keep context paths user-selected, limit transmitted content to reviewed files, handle exclusions and cancellation, and require explicit input review on rebuild. No fabricated prior builds. |
| 049–052 | Create explicitly named volumes and networks without acquiring Compose ownership. For volume reads, use a temporary application-owned container with a read-only mount and Engine archive API. Avoid host mount access, writes and implicit image downloads. Validate paths and archive entries. Remove only the exact helper without deleting volumes. Confirm disruption before disconnecting exact peers. |
| 053 | Explicit profiles with strict host-key verification and trusted key or agent authentication only. An OpenSSH Unix socket tunnel is permitted with structured arguments, no remote command, a private socket directory and owned lifetime. Test independently before switching. Never accept unknown keys automatically. No remote fallback. |
| 054–055 | Open exec only by intentional user action on an eligible running container. Scope input and output to that session, terminate on close and exclude transcript from diagnostics. File viewing uses bounded read-only Engine operations with path validation and no writes. |

Use controlled test services and disposable fixtures for external effects. No publication
to a user's registry, remote host or production daemon is implied by implementation.


## Restart

Restart applies to existing running containers only, including all running
members of a project regardless of list filters. Show names and full IDs and
warn about interruption. Cancel is the default. Recheck fresh inventory when
confirming and inspect each exact ID before submitting the Engine restart.
Allow four targets at once, ten seconds for graceful shutdown and a default
15-second timeout per Engine request. On shutdown cancel queued work before
submission. An accepted restart may still finish after a timeout or exit.
Never retry automatically. Confirm a changed start time and running state
by inspection and check the refreshed container inventory before reporting
success. Preserve separate results in the reviewed order.

## Log export

Export snapshots all retained rows matching the current search and project
service, across the entire console. Empty filters include every retained row.
Text selection and scroll position do not affect the file. Freeze on Export
before the warning and file chooser. State the source, count, initial history
limit and any known loss or truncation in the review. Save only console text
as UTF-8, including time, project source labels and stream names. Require a
new local file, protect it with owner-only permissions and never replace an
existing path. Cancellation writes nothing. Keep log content and export paths
out of diagnostics.

## Compose file

Treat a common project configuration label as an unverified hint only. The
Compose file tab opens a blank local picker on request. Accept a regular
file of at most 256 KiB containing UTF-8 text without NUL bytes. Reject
symbolic links at the final path component. Display the complete snapshot
and its selected path read-only. Cancel preserves the previous snapshot.
A failed selection clears old text and reports the problem. Leaving the tab,
changing project or changing connection discards the selection. Never follow
includes, expand variables, run a project operation or log the path or text.

## Registry browsing and pull

Support trusted local Distribution v2 registries on numeric IPv4 loopback
with an explicit port, accessible at the same address from the desktop and
the local Engine. Browsing uses anonymous HTTP, without credentials,
redirects or proxy discovery. Reject multi-page lists and bound each list
to 500 items, 1 MiB and eight seconds. Never pass a registry response body
or Engine failure text into notices. Anonymous access denial is terminal.

Review the full repository and explicit tag, with Cancel focused. Check
local occupancy immediately before the Engine pull. Abort on an existing
tag or an inconclusive check. Other clients can race that check because the
Engine pull API has no conditional creation option. Cancel the request on
user action, session loss, shutdown or after 15 minutes. A submitted pull
can leave layers or complete after cancellation. Refresh images after the
attempt. Verify the inspected ID and exact tag together before success.

## Local tags

Review the immutable source ID and exact local name. Require a lowercase
repository path in Docker's familiar spelling or a loopback reference in
the registry scope above. Require an explicit case-sensitive tag of up to
128 ASCII letters, digits, underscores, dots or hyphens, beginning with a
letter, digit or underscore. Tagging never contacts the registry.

Reject stale sessions and concurrent app tag or pull requests. Inspect the
source ID and require a definitive missing destination immediately before
submission. Reject occupied names even on the same image. Other clients can
race the check because the Engine has no atomic create-only tag operation.
Submit once by immutable ID. Inspect the destination, refresh images and
require the exact tag on that ID before reporting success.

## Registry push

Use the same trusted anonymous loopback scope as pull. Choose one existing
local alias, review the immutable source ID and exact destination separately,
and focus Cancel. No registry request occurs before confirmation. Require
an explicit Distribution missing-manifest or missing-name response and
inspect the local alias against the reviewed ID just before submission.
Never push all tags. Other clients can race these checks because the Engine
push API cannot reserve either tag.

Use the pull cancellation rules and shared image write lock. Report that
a submitted push may leave layers or publish the tag even after cancellation.
Refresh local images and verify the exact remote tag via a bounded manifest
GET. Require a single-image schema 2 or OCI manifest with SHA-256 matching
the registry digest and configuration digest matching the source ID. A
manifest index or an inconclusive check cannot establish success.

## Run container

Pin a full local SHA-256 image ID and connection generation. Display a
local tag where available. Require a fresh image and container inventory
and a free container name including stopped containers. Check again at
submission. The Engine resolves races with other clients.

Support explicit IPv4 or IPv6 TCP and UDP bindings on ports 1–65535.
Reject overlapping host sockets and publishing with networking disabled.
Offer default bridge, disabled networking or an existing user-defined
bridge by ID. Mount existing named volumes or absolute bind sources
below root, with unique absolute container targets below root. No empty,
dot or parent path segments. Bind paths refer to the Engine host.

Pass environment values and optional command arguments literally. Support
an absolute working directory and read-only root filesystem. Redact values,
arguments and paths in the display-only preview. Never log the payload.
Only a validated request may create a container. On success retain its
exact ID for the separate start operation and any explicit recovery.

## Build history

Use the application's Engine build stream for the current connection
generation. Assign a sequence number per submitted attempt, including
repeated tags. Keep the latest 20 attempts in memory only. Discard history
on connection replacement or exit. Limit each output prefix to 256 KiB and
128 classic builder steps. Mark loss explicitly. Keep output out of
diagnostics and treat it as potentially sensitive.

Measure elapsed time with the application monotonic clock. Step intervals
run from observing a numbered Engine step until the next step or terminal
result. Show explicit cache hits. Keep missing step or output data unavailable.
A tag, an image timestamp or a success-like log line cannot prove success.

## Build execution

Use the connected Linux Engine's native platform and classic builder.
Require an explicit local tag, absolute folder and root UTF-8 Dockerfile
(up to 64 KiB). Allow up to 127 additional explicitly named regular files.
Reject hidden paths, common key and credential names, symbolic and hard
links, nested mount crossings and traversal. Apply both root ignore files
(`.dockerignore` and `Dockerfile.dockerignore`, 64 KiB each) to extra
files. Support simple paths and star globs, conservatively matching across
directories. Reject unsupported rules including negation. Always include
Dockerfile. Never upload an ignore file, credentials or build arguments.

Review the in-memory snapshot, up to 16 MiB of file contents, by file
name and size with Dockerfile text. Warn about local tag replacement and
sensitive output. RUN networking is disabled. Base image and URL downloads
remain possible. Rebuild prefills only the tag. Discard paths and content
after submission or dismissal. Cancel by dropping the request on explicit
cancel, connection loss, exit or a 30-minute timeout. A completed tag or
layers can remain. Refresh images after each attempt. Require an Engine
result ID, matching inspected identity and platform, and the same ID with
the exact tag in refreshed inventory before reporting success.

## Named volume creation

WR-T049 accepts exact names matching `[A-Za-z0-9][A-Za-z0-9_.-]{1,254}`.
Use the local driver without options. The sole label is
`io.github.native-docker-desktop.creation-id`, a random 128-bit value
generated separately for each request. Require a current volume inventory,
a matching session and an explicit missing-volume response to inspection.
Docker may return an existing volume after a concurrent create. Verify the
name, driver and label on the response and confirm that volume in a fresh
listing. Report any uncertain outcome without retrying or deleting anything.

## Volume contents

On **Read volume**, require a fresh selection and a local volume without
driver options. Compare the inspected volume before and after creating a
temporary stopped container. Choose a local image by immutable ID without
declared volumes from the 32 smallest. Never pull or start it. Use a random
mount target, a read-only mount with copy-up disabled and a read-only root.
Verify the single mount and download only its root through the archive API.
If the Engine cannot mount it read-only, fail closed. Docker has no atomic
mount-by-volume-ID API. Concurrent deletion can recreate the name, so verify
metadata again before reading and never remove a volume during cleanup.

Bound reads to 30 seconds plus helper creation and cleanup in flight.
Await cleanup on cancellation and normal exit. Use exact-ID, non-forced
removal without deleting volumes. An unreachable Engine or abrupt process
termination can leave a stopped helper named `wr-reader-…`.

Limit the archive to 32 MiB, 4,096 entries and 16 MiB per file. Accept only
regular files and directories with safe relative UTF-8 paths, a single root,
ordered parents and no duplicates. Reject links and extended headers.
Preview UTF-8 text up to 64 KiB. Discard snapshots on exit from Files.
Save a single file or rebuild a tar with private modes and no original
metadata. Use a private temporary sibling and no-replace commit. Cancellation
before commit and write errors discard the temporary file. The volume may
change during a read. This feature does not provide a consistent database backup.

## Local network creation

WR-T051 creates one local bridge, optionally internal. Names match
`[A-Za-z0-9][A-Za-z0-9_.-]{0,254}`, excluding bridge, host and none.
Empty address fields let Docker choose the IPv4 settings. Otherwise
require one private IPv4 subnet in canonical CIDR notation. An optional
allocation range must be a canonical CIDR within that subnet. Both must
have at least four addresses. An explicit gateway must be an IPv4 host
inside the subnet, excluding the network and broadcast addresses.

Check exact name conflicts and IPv4 subnet overlap against the current
inventory and a new Engine listing before submission. Send no labels and
attach no containers. After a single create attempt, refresh Networks.
Require a new full ID from the response and verify the same ID, name,
driver, scope, internal flag and requested addressing before opening it.
Report ambiguous outcomes without retry or deletion. Never infer Compose
membership from the name.

## Network attachments

WR-T052 supports running containers on user-defined local bridges, including
Compose bridges. Exclude built-in networks, ingress and host or disabled
networking. Require current inventory and consistent membership from both
peers. Review names and full IDs, warn about disruption and default to
Cancel. Recheck both identities, state and membership immediately before
submission. A disconnect must still match the reviewed endpoint ID.

Send one request using full network and container IDs, without force or
automatic retry. Refresh both inventories after success or failure and
verify the result against network inspection and the container list.
Docker cannot condition a disconnect on endpoint ID, so external changes
between verification and submission remain possible. Attachment does not
grant ownership or modify any Compose cleanup decision.

## SSH profiles

Local discovery still rejects remote URLs. Only an explicit SSH profile can
override it. Store destination fields and selection in private settings.
Use the desktop SSH agent exclusively and require preverified keys in
`$HOME/.ssh/known_hosts`. Ignore SSH configuration and never write trust
data, forward the agent, execute a remote command or accept a password.
A draft must pass an independent handshake before Save and switch. Recheck
on activation and reuse the negotiated tunnel. Auto-connect and retries
stay on the selected endpoint. Close obsolete tunnels and isolate each
session by generation. Bind paths and published ports target the Engine
host. Loopback registry browsing, pull and push require a local connection.

## Interactive terminal (WX-FR-054)

Opening the tab performs no exec. Open terminal requires a fresh, running
container in the active connection generation. Verify the full container ID
before exec and the exec-to-container binding before attaching. Use the
container's configured user, no privileged flag or user override, and one
fixed executable selected in Settings (`/bin/sh` by default, or `/bin/bash`).
No host shell or command construction. The user can change container data.

Allocate an interactive TTY. Send keystrokes, control characters and measured
row/column changes only over the current session's private channels. Bound
the queues and retain only the visible VT screen in memory. Do not log, export
or replay input, output or raw errors. Closing the terminal, leaving the tab,
changing selection, stopping the container or losing the connection cancels
the session and clears its screen. Never reattach automatically. On close,
request interrupt and EOF before dropping the attachment. Engine exec has no
kill endpoint. A detached job or process ignoring EOF may survive, especially
after transport loss. Report process exit only when confirmed by exec inspect.

## Container files (WX-FR-055)

Opening Files makes no request. On Open path, Enter, Up or activating an
ordinary entry, request an archive by full ID on the selected Engine.
Support running and stopped containers with fresh inventory. Accept absolute
UTF-8 Linux paths up to 4,096 bytes with components up to 255 bytes. Reject
empty, dot and parent components, control characters, backslashes and colons.
Allow the root path. Docker resolves intermediate components, including
symbolic links and mounted directories, in the container namespace.

Validate the archive root and child names without extracting anything.
Display links and special files as unavailable. Never interpret a link
target. Docker can return an individual hard-linked file as ordinary data.
Reject extended headers. Limit recursive input to 32 MiB and 4,096 headers.
Show at most 512 direct children and mark a limited result partial. Allow
a more specific path even when listing a parent fails. Preview complete
UTF-8 regular files through 64 KiB, rejecting controls except tab, CR and LF.
The Engine may read data inaccessible to the configured container user.

Cancel on request, path edit, tab exit, selection or connection change,
shutdown or after 15 seconds. Drop obsolete replies and discard old content.
Keep file paths, data and raw failures out of application diagnostics.
Do not start a helper or exec, edit, upload, export or persist any file.
