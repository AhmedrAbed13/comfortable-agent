# Contributing to Comfortable Agent

Thanks for helping improve Comfortable Agent.

## Before opening an issue

- Search existing issues to avoid duplicates.
- Include your Linux distribution, desktop environment, session type (Wayland or X11), and relevant logs.
- Never attach API keys, passwords, private screen recordings, or personal files.

## Development principles

1. Prefer Linux desktop portals over compositor-specific or undocumented workarounds.
2. Privileged capabilities must be opt-in, visible, and revocable.
3. Keep the idle application lightweight.
4. Keep engine integrations behind small interfaces; do not couple the UI to one model provider.
5. Do not add telemetry, screen upload, or remote listeners without explicit user-facing controls and documentation.
6. Add tests or CI checks for behavior changes where practical.

## Pull requests

- Explain the problem and the implementation.
- Keep changes focused.
- Update documentation when behavior or permissions change.
- Confirm that no secrets or personal data are included.
