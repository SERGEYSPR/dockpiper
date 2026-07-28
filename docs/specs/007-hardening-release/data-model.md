# Data Model 007: Hardening and Release

## User-facing error

```text
UserError
  ├── operation
  ├── resource_kind?
  ├── resource_id?
  ├── category
  ├── message
  ├── state_may_be_partial
  └── recovery_action?
```

## Diagnostic report

```text
DiagnosticReport
  ├── application_build
  ├── linux_session
  ├── redacted_endpoint
  ├── engine_versions?
  ├── recent_safe_errors
  ├── inventory_freshness_and_counts
  └── recent_project_deletion_outcomes
```

The report is constructed from an allow-list. It cannot accept arbitrary
serialized domain or gateway objects.

## Release evidence

```text
AcceptanceEvidence
  ├── requirement_id
  ├── scenario_id?
  ├── verification_command_or_procedure
  ├── artifact_or_result
  ├── environment
  └── status
```

