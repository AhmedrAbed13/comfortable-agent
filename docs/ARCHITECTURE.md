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
6. Each JPEG frame updates a latest-frame slot and is emitted to the UI as a screen-frame event. The capture worker continues receiving a real PipeWire stream; it does not take periodic operating-system screenshots.
7. When the user explicitly starts Live feed, a background observer forwards the newest available frame to the connected OpenCode session. It skips stale intermediate frames rather than building a backlog, waits for the model's current response, and then forwards the newest frame available. Meaningful assistant findings are emitted back into the chat.
8. The user can stop the agent feed independently from screen sharing, or stop screen sharing to stop both. Closing the app also stops the worker.

DMA-BUF-only buffers are skipped in this initial implementation. OpenCode's session API accepts image messages, not a native continuous video input stream. Therefore the desktop source is continuously streamed by PipeWire, while AI interpretation is a sequential stream of the freshest frames and is limited by model inference speed. It is not a hard real-time video model.

## Agent engine path

The UI talks to Rust commands rather than calling OpenCode directly. The initial adapter:

1. Checks whether an OpenCode server is reachable on 127.0.0.1:4096.
2. Starts `opencode serve` only after the user chooses Connect, if no server is already running.
3. Tracks and stops only the child process started by this app.
4. Creates or reuses an OpenCode session.
5. Sends the task and optional one-time frame to the session prompt endpoint.
6. For live observation, repeatedly sends the freshest frame from the ongoing PipeWire stream as an image message, waits for the model response, and continues with the newest frame. It does not request a new screenshot from the operating system for each iteration.
7. Emits meaningful observation results to the chat and supports stopping the observer without stopping screen sharing.

The current task adapter waits for the response rather than streaming tokens into the UI. Live observation is sequential because the OpenCode API accepts image messages rather than a native real-time video stream. The model/provider used by OpenCode depends on the user's OpenCode configuration.

## Input-control path

The initial input adapter uses Enigo's libei client path, which requests an XDG RemoteDesktop portal session and obtains the EIS connection only after the desktop grants access. The UI exposes a persistent active-control state and an emergency-stop action. OpenCode is instructed to return a bounded `<COMFORTABLE_ACTIONS>` JSON proposal for supported pointer, click, scroll, text, and navigation-key actions. The frontend validates the proposal, displays every action, and sends it to Rust only after the user selects Approve. Rust validates the action types, coordinates, lengths, and count again before sending events. Plans may launch only Files, the default browser, or a terminal. Process execution is not performed through a shell: only exact built-in diagnostic commands (such as `pwd`, `ls`, `df -h`, and version checks) are accepted. Arbitrary commands, scripts, `sudo`, shell operators, and command chaining are rejected. Dropping the controller ends the input session. The libei backend is experimental and has not yet been validated on the target desktop; it should be treated as a Wayland/GNOME-oriented path, not as universal Linux input support.

No hidden startup, stealth persistence, or remote-control listener is part of the design.

## Validation boundary

The screen-capture and OpenCode paths are initial implementations. CI checks formatting, compilation, tests, and Linux packaging, but passing CI cannot replace testing the actual portal and PipeWire behavior on the target desktop session. The first supported validation target is Linux Mint GNOME; Wayland and X11 behavior must be tested separately.