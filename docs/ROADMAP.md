# Roadmap

This roadmap distinguishes implemented code from platform validation and the remaining release work.

## Milestone 1 — Desktop foundation

- [x] Public repository and MIT license.
- [x] Tauri 2 + Rust application shell.
- [x] Lightweight static UI.
- [x] Linux session, portal, and runtime diagnostics.
- [x] Opt-in OpenCode server lifecycle bound to loopback.
- [x] OpenCode session creation and task request/response adapter.
- [x] CI formatting, JavaScript syntax, compilation, and unit-test checks.\n- [x] Debian and AppImage package generation and artifact upload in CI.

## Milestone 2 — Real screen streaming

- [x] Request screen sharing through the XDG ScreenCast portal.
- [x] Consume the approved PipeWire stream in a native worker.
- [x] Convert supported shared-memory BGRA/BGRx/RGBA/RGBx frames to JPEG.
- [x] Deliver frames to the desktop UI and show a live preview.
- [x] Provide explicit Share and Stop controls.
- [x] Maintain a latest-frame buffer from the active PipeWire stream.
- [x] Forward fresh frames into an OpenCode session while live observation is enabled.
- [x] Skip stale intermediate frames instead of queuing a backlog.
- [x] Add separate start/stop controls for the agent feed.
- [ ] Validate the complete flow on Linux Mint GNOME under Wayland and X11.
- [ ] Improve worker cancellation, portal-session cleanup, and stream error recovery.
- [ ] Add configurable resolution and analysis cadence.

## Milestone 3 — Agent communication

- [x] Detect and connect to the local OpenCode API.
- [x] Create and retain an OpenCode session.
- [x] Send a task and optional user-approved current-screen frame.
- [x] Display the returned assistant text in the workspace.
- [ ] Stream assistant output incrementally instead of waiting for completion.
- [ ] Add a native video-capable inference transport when the selected agent engine supports it.
- [ ] Introduce a provider interface so the engine is replaceable.

## Milestone 4 — Permissioned desktop interaction

- [x] Request RemoteDesktop access through the desktop portal after an explicit Enable control action.
- [x] Integrate the initial EIS/libei input path.
- [x] Add a persistent active-control indicator and emergency stop.
- [x] Require explicit in-app approval before each bounded agent action sequence.
- [x] Allowlist launching Files, the default browser, and a terminal.
- [x] Restrict process execution to exact built-in diagnostic commands without invoking a shell.
- [ ] Validate pointer, keyboard, and text entry on supported GNOME Wayland sessions.
- [ ] Add tested X11 and additional compositor support or clearly detect unsupported sessions.

## Milestone 5 — Releases

- [x] Produce and upload Debian and AppImage packages in CI.
- [ ] Install and smoke-test the generated packages on a clean Linux environment.
- [ ] Add checksums and release notes.
- [ ] Document installation and troubleshooting for Linux Mint.

## Current release boundary

The repository is an active development build, not a fully validated release. The agent can propose bounded app launches and desktop input actions, but each plan requires explicit user approval. The command runner is an exact-match diagnostic allowlist, not an arbitrary shell. Screen capture and RemoteDesktop/libei input still need real-device testing on the target desktop.