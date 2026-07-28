# Research 005: Image Management

Docker image IDs are content identities while tags are mutable references.
Engine removal may untag a reference, delete image content, or return several
records. The UI therefore must not model one row per tag or equate one untag
record with complete content deletion.

The Engine is authoritative for conflicts. Local usage derived from all
containers improves explanation but can race with external changes.

Reference: <https://docs.docker.com/reference/api/engine/>

Rejected for the first release: force removal, prune, and registry operations
because they expand destructive scope and authentication requirements.

