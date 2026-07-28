# Research 006: Volume Management

Docker named volumes are Engine objects with metadata and may be referenced by
running or stopped containers. Usage projection must therefore use the complete
container inventory rather than runtime state alone.

The Engine rejects removal of in-use volumes. Local preflight is explanatory
and cannot replace that authority because attachment can change concurrently.

Reference: <https://docs.docker.com/engine/storage/volumes/>

Default Compose down preserves named volumes:
<https://docs.docker.com/reference/cli/docker/compose/down/>

Directly browsing Engine mount paths is rejected because it bypasses Docker
ownership, permissions, and abstraction boundaries.

