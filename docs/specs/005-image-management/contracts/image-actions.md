# Contract 005: Image Actions

```text
inspect_image(image_id) -> ImageDetails
remove_image(exact_reference_or_id, force = false, prune_children = false)
  -> [ImageRemovalRecord]
```

The product adapter always supplies `force=false`. Any library option that
would prune or delete additional unconfirmed content is disabled.

After success or conflict, the caller requests authoritative image and
container refresh.

