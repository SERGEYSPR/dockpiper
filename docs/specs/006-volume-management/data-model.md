# Data Model 006: Volume Management

```text
VolumeView
  ├── summary: VolumeSummary
  └── attachments: [VolumeAttachment]

VolumeAttachment
  ├── container_id
  ├── container_name
  ├── destination
  └── read_only
```

Invariants:

- Identity is the exact volume name.
- Only mount type `volume` contributes an attachment.
- Running and stopped containers contribute equally.
- `can_remove` is true only when attachments are empty and inventory is fresh.
- Local eligibility never converts an Engine conflict into success.

