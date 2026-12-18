# Data Model 005: Image Management

```text
ImageView
  ├── image_id
  ├── tags
  ├── digests
  ├── created_at
  ├── size_bytes
  ├── dangling
  └── references: [ContainerReference]

ImageRemovalRecord
  ├── Untagged(reference)
  └── Deleted(content_id)

ImageRemovalPlan
  ├── connection_generation
  ├── captured_at
  ├── image_id
  ├── exact_reference
  └── known_references
```

Invariants:

- One `ImageView` per full image ID.
- Empty tags render as dangling/untagged, not `latest`.
- A stopped container is a reference.
- Removal targets an exact confirmed reference or ID and never enables force.
- Removal is eligible only while image and complete container inventories are
  fresh and no known container reference exists.
