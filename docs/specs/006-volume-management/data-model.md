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

VolumeRemovalPlan
  ├── connection_generation
  ├── captured_at
  ├── exact volume_name
  └── known_attachments
```

Invariants:

- Identity is the exact volume name.
- Only mount type `volume` contributes an attachment.
- Running and stopped containers contribute equally.
- `can_remove` is true only when attachments are empty and inventory is fresh.
- Confirmation matches the exact, case-sensitive volume name with no trimming.
- Removal plans are valid only for the connection generation that produced
  them.
- Local eligibility never converts an Engine conflict into success.
