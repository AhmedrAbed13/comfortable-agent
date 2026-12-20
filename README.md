# Comfortable Agent

**A lightweight, open-source desktop agent for Linux.**

Comfortable Agent gives OpenCode a live, permissioned view of your Linux desktop and lets it propose bounded tasks for your approval before acting.

> **Development status:** the Tauri desktop shell, consent-based PipeWire live preview, OpenCode task messaging, and latest-frame relay are implemented. PipeWire streams continuously, while OpenCode receives fresh image frames sequentially (up to 2 frames per second when the model is ready), not native video. The RemoteDesktop/libei input path requires Linux desktop permission and a separate in-app approval for every proposed action plan. Plans can open Files, the default browser, or a terminal; the command runner accepts only exact built-in diagnostic commands and does not invoke a shell. CI has produced Debian and AppImage packages, but live screen sharing and input behavior still need testing on a real Linux desktop.

## Project goals

- A genuinely live desktop stream from PipeWire, not repeated OS screenshots.
- Screen capture through the desktop's consent-based XDG ScreenCast portal and PipeWire.
- Explicit, visible, revocable permission before any screen capture or input control.
- User-approved app launching and bounded mouse/keyboard actions through supported Linux desktop interfaces, plus a small exact-match allowlist of safe diagnostic commands.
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
- [x] Allowlisted launch actions for Files, the default browser, and the terminal.
- [x] Exact-match safe-command allowlist; no arbitrary shell, scripts, sudo, or command chaining.
- [ ] Validate mouse, keyboard, and text entry on supported GNOME Wayland sessions; document unsupported desktops.
- [x] Debian and AppImage packages produced by the Linux CI workflow.\n- [ ] Install and smoke-test the packages on Linux Mint GNOME.

## Technology

| Area | Choice |
| --- | --- |
| Desktop shell | [Tauri 2](https://v2.tauri.app/) |
| Native application logic | Rust |
| Linux screen capture | XDG Desktop Portal + PipeWire |
| Linux input control | XDG RemoteDesktop portal + EIS/libei |
| Initial agent engine | [OpenCode](https://opencode.ai/) local server |
| Frontend | HTML, CSS, and vanilla JavaScript |

Tauri uses the system WebView on Linux rather than bundling a full browser runtime. Screen capture and desktop input use the desktop's consent-based portals. App launches and desktop actions are shown in a review panel and require explicit in-app approval. Terminal command execution is restricted to exact built-in diagnostic commands; arbitrary shell execution is disabled.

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
- Every proposed action plan must be reviewed and explicitly approved before any action runs.
- Only Files, the default browser, and a terminal can be launched through app actions.
- The built-in command runner uses an exact-match allowlist and never invokes a shell.\n- Every typed string is shown in the action preview and requires approval; the agent is instructed not to type shell commands into a terminal.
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
