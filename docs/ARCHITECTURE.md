# Architecture

## Product shape

Comfortable Agent is a local desktop application. Its UI, Linux integration layer, and agent-engine adapter are separate so screen capture, input control, and model providers can evolve independently.

    Tauri desktop UI (status, live view, task panel)
                       |
                Tauri commands/events
                       |
                   Rust core
          diagnostics, process lifecycle,
              capture worker, API adapter
                /             \
               /               \
    Linux desktop layer      Agent engine layer
    XDG Portal / PipeWire    OpenCode local HTTP API
    RemoteDesktop / EIS     future provider adapters

## Screen capture path

The current implementation follows this flow:

1. The user explicitly selects Share screen.
2. A separate worker asks the XDG ScreenCast portal to create a session.
3. The desktop displays its native source-selection and permission UI.
4. The worker consumes the approved PipeWire stream.
5. Supported shared-memory BGRA/BGRx/RGBA/RGBx frames are converted to RGB and JPEG.
6. JPEG frames are sent to the Tauri process and emitted to the UI as screen-frame events.
7. The user can stop capture from the visible Stop control; closing the app also stops the worker.

DMA-BUF-only buffers are skipped in this initial implementation. The current preview is a live frame stream, but it is not yet an AI video-analysis pipeline. The task composer can attach the current displayed frame when the user enables that option.

## Agent engine path

The UI talks to Rust commands rather than calling OpenCode directly. The initial adapter:

1. Checks whether an OpenCode server is reachable on 127.0.0.1:4096.
2. Starts `opencode serve` only after the user chooses Connect, if no server is already running.
3. Tracks and stops only the child process started by this app.
4. Creates or reuses an OpenCode session.
5. Sends the task and optional approved screen frame to the session prompt endpoint.
6. Waits for the task to finish and displays the latest assistant text.

The current adapter waits for the response rather than streaming tokens into the UI. The model/provider used by OpenCode depends on the user's OpenCode configuration.

## Input-control path

Input control is not implemented yet. The planned backend uses the XDG RemoteDesktop portal and an EIS/libei-compatible event path where available. It must obtain explicit permission, display a persistent active-control state, and stop sending events immediately when access is revoked or the emergency stop is used.

No hidden startup, stealth persistence, or remote-control listener is part of the design.

## Validation boundary

The screen-capture and OpenCode paths are initial implementations. CI checks formatting, compilation, tests, and Linux packaging, but passing CI cannot replace testing the actual portal and PipeWire behavior on the target desktop session. The first supported validation target is Linux Mint GNOME; Wayland and X11 behavior must be tested separately.