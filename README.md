# Comfortable Agent

**A lightweight, open-source desktop agent for Linux.**

Comfortable Agent is being built to give a local AI agent a clear, responsive view of your desktop and carefully permissioned control of your own computer.

> **Development status:** the desktop shell, PipeWire live preview, and an initial live-frame relay into an OpenCode session are implemented in code. The relay forwards the newest frame from the continuous stream at up to 2 frames per second whenever the model is ready for another observation; it does not ask the operating system for repeated screenshots. OpenCode currently accepts image messages rather than a native real-time video stream, so model observation is sequential and limited by inference speed. The first RemoteDesktop/libei input path and action-review UI are now implemented in code: the user must grant OS permission and approve each proposed action plan. The libei path is experimental and still requires real-device validation; this is not yet a verified Skydive-equivalent release.

## Project goals

- A genuinely live desktop stream from PipeWire, not repeated OS screenshots.
- Screen capture through the desktop's consent-based XDG ScreenCast portal and PipeWire.
- Explicit, visible, revocable permission before any screen capture or input control.
- Mouse and keyboard control through supported Linux desktop interfaces, with a prominent stop control.
- An agent-engine adapter layer, starting with OpenCode and designed to remain replaceable.
- A responsive interface with low idle resource usage.
- Public source code, reproducible builds, and clear documentation.

## Current foundation

- [x] Public GitHub repository and MIT license.
- [x] Tauri 2 + Rust desktop application structure.
- [x] Lightweight static frontend (no bundled Chromium, no frontend package manager required).
- [x] Linux desktop/session diagnostics.
- [x] Opt-in OpenCode server launcher bound to `127.0.0.1` on port `4096`.
- [x] Stop only the OpenCode child process started by Comfortable Agent.
- [x] XDG ScreenCast portal permission flow and PipeWire frame worker (initial implementation).
- [x] Live JPEG preview pipeline from the PipeWire stream (initial implementation; device/compositor testing still required).
- [x] Latest-frame relay from the live stream into the connected OpenCode session.
- [x] Start/stop controls for live agent observation, with meaningful findings shown in the chat.
- [x] OpenCode session creation and task messaging adapter (initial implementation).
- [x] Initial RemoteDesktop/libei input adapter, enabled only after an explicit user permission request.
- [x] Bounded action proposals with a review screen, per-plan approval, and emergency stop.
- [ ] Validate mouse, keyboard, and text entry on supported GNOME Wayland sessions; document unsupported desktops.
- [ ] Linux packaging and release artifacts.

## Technology

| Area | Choice |
| --- | --- |
| Desktop shell | [Tauri 2](https://v2.tauri.app/) |
| Native application logic | Rust |
| Linux screen capture | XDG Desktop Portal + PipeWire |
| Linux input control | XDG RemoteDesktop portal + EIS/libei |
| Initial agent engine | [OpenCode](https://opencode.ai/) local server |
| Frontend | HTML, CSS, and vanilla JavaScript |

Tauri uses the system WebView on Linux rather than bundling a full browser runtime. The capture and input paths are being designed around desktop portals so the user can approve and revoke access.

## Build on Linux Mint / Ubuntu

Install the Tauri Linux prerequisites:

```bash
sudo apt update
sudo apt install -y build-essential curl wget file libssl-dev \
  libayatana-appindicator3-dev librsvg2-dev libwebkit2gtk-4.1-dev libpipewire-0.3-dev libxkbcommon-dev
```

Install the stable Rust toolchain using the official instructions at <https://www.rust-lang.org/tools/install>, then build:

```bash
git clone https://github.com/AhmedrAbed13/comfortable-agent.git
cd comfortable-agent
cd src-tauri
cargo tauri build
```

To run in development mode, install the Tauri CLI and use:

```bash
cargo install tauri-cli --version '^2' --locked
cd src-tauri
cargo tauri dev
```

The Linux build requires WebKitGTK 4.1 and the other system development packages listed in the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

## OpenCode connection

The app does **not** start a server automatically. The user chooses when to connect. The current launcher runs:

```bash
opencode serve --hostname 127.0.0.1 --port 4096
```

Binding to loopback keeps the server local to this computer. Comfortable Agent tracks only the child process it starts and does not terminate a separately started OpenCode server.

OpenCode must already be installed and available in `PATH`. See the [OpenCode server documentation](https://opencode.ai/docs/server/).

## Safety and privacy

- No hidden screen recording or background input control.
- Desktop input is disabled by default; the user must enable it through the OS permission dialog.
- The agent can only submit a bounded proposal; every proposal requires a separate user approval.
- Emergency stop drops the active input session immediately.
- No automatic launch of screen sharing.
- The user must explicitly start each privileged capability.
- A visible stop action is a core product requirement.
- No remote network listener is exposed by the OpenCode launcher.
- No API keys or credentials belong in this repository.
- Screen frames and task content should remain local unless the user deliberately chooses an external model/provider.

See [SECURITY.md](SECURITY.md) and [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Contributing

Issues and pull requests are welcome. Please read [CONTRIBUTING.md](CONTRIBUTING.md) before proposing changes.

## License

MIT — see [LICENSE](LICENSE).
