# Roadmap

This roadmap is ordered around getting the foundations right before exposing privileged controls.

## Milestone 1 — Desktop foundation

- [x] Public repository and MIT license.
- [x] Tauri 2 + Rust application shell.
- [x] Lightweight static UI.
- [x] Linux session and dependency diagnostics.
- [x] Opt-in loopback OpenCode server lifecycle.
- [ ] CI build verification on Linux.

## Milestone 2 — Real screen streaming

- [ ] Request screen sharing through XDG ScreenCast.
- [ ] Consume the approved PipeWire stream natively.
- [ ] Deliver frames to the UI with bounded buffering.
- [ ] Display the actual live stream and stream metadata.
- [ ] Handle cancellation, disconnect, and portal session cleanup.

## Milestone 3 — Agent communication

- [ ] Detect and connect to the local OpenCode API.
- [ ] Create and select sessions.
- [ ] Send prompts and display streamed responses.
- [ ] Keep engine APIs behind a provider interface.

## Milestone 4 — Permissioned desktop interaction

- [ ] Request RemoteDesktop access explicitly.
- [ ] Integrate an EIS/libei-compatible event path.
- [ ] Add visible active-control indicator and emergency stop.
- [ ] Test Wayland/GNOME behavior and document unsupported environments.

## Milestone 5 — Releases

- [ ] Produce and test Debian packages and AppImage artifacts.
- [ ] Add checksums and release notes.
- [ ] Document installation and troubleshooting for Linux Mint.
