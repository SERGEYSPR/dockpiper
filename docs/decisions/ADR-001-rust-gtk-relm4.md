# ADR-001: Rust, GTK 4, libadwaita, and Relm4

Status: Accepted  
Date: 2026-07-29

## Context

The product is Linux-first, long-running, event-driven, and needs a responsive
native interface without embedding a browser runtime or VM.

## Decision

Use:

- Rust for application and domain code;
- GTK 4 and libadwaita for Linux desktop UI and integration;
- Relm4 for typed component messages and asynchronous UI coordination;
- Tokio for Docker operations and streams;
- Serde for normalized data;
- tracing for structured diagnostics.

## Consequences

- The application has a native GTK dependency and GNOME-oriented appearance.
- GTK work remains on the main thread.
- Async tasks communicate through typed component messages.
- Contributors require Rust and GTK development packages.
- The application does not depend on Chromium, Node.js, or a webview.

## Alternatives considered

- Tauri: productive dashboard UI but adds WebKitGTK behavior and frontend/backend
  boundaries unnecessary for this Linux-only product.
- Electron: mature but resource-heavy for the intended scope.
- Qt: capable and cross-platform, but cross-platform delivery is not a
  first-release goal.

