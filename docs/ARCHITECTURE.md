# Architecture

## Product shape

Comfortable Agent is a local desktop application. Its user interface, Linux integration layer, and agent-engine adapters are separate so that screen capture, input control, and model providers can evolve independently.

    Tauri desktop UI (status, live view, task panel)
                       |
                Tauri commands/events
                       |
                   Rust core
             diagnostics and lifecycle
                /             \
               /               \
    Linux desktop layer      Agent engine layer
    XDG Portal / PipeWire    OpenCode adapter
    RemoteDesktop / EIS     future adapters

## Screen capture path

The planned capture flow is:

1. The user explicitly selects Share screen.
2. The app asks the XDG ScreenCast portal to create a session.
3. The desktop displays its native source-selection and permission UI.
4. The approved PipeWire stream is consumed by the native capture worker.
5. Frames are delivered to the UI through a bounded, back-pressure-aware channel.
6. Stopping or closing the app closes the portal session and releases the PipeWire resources.

The UI must not simulate a live feed with repeated screenshots. Frame rate, resolution, and analysis cadence should be independently configurable.

## Input-control path

Input control will use the XDG RemoteDesktop portal and an EIS/libei-compatible backend where available. The application must obtain explicit permission, display a persistent active-control state, and stop sending events immediately when control is revoked or the stop action is used.

No hidden startup, stealth persistence, or remote-control listener is part of the design.

## Agent engine path

The UI talks to a Rust engine interface, not directly to a particular model provider. The first integration is OpenCode's local HTTP server. The server launcher binds to 127.0.0.1; it is started only after the user presses Connect.

Future adapters may support other local agent engines without changing the capture subsystem.

## Current implementation boundary

The initial code contains the Tauri shell, basic environment diagnostics, and an opt-in OpenCode server process manager. It does not yet consume PipeWire frames, expose a screen preview, send agent prompts, or inject input events. Those features remain disabled until their complete permission and lifecycle paths are implemented.
