# Security Policy

## Reporting a vulnerability

Please do not publish exploit details, credentials, private screen content, or other sensitive information in a public issue.

For now, report suspected security issues privately through the repository owner's GitHub contact options. Include the affected version/commit, impact, and safe reproduction notes. Do not include real passwords, API keys, or private data.

## Security design requirements

- Screen capture and input control must be initiated by a clear user action.
- The operating system permission flow must be used wherever available.
- The app must show when capture or control is active and provide an immediate stop action.
- Local agent services must bind to loopback by default.
- The app must not silently persist screen-capture or input-control permissions.
- Credentials must not be committed to Git or written to logs.
- External model providers must be opt-in and clearly identified.

The XDG ScreenCast/PipeWire capture path and visible stop controls have an initial implementation and require validation on real Linux desktop sessions. An initial RemoteDesktop/libei input path is implemented behind an explicit OS permission request. Agent action plans are bounded and require a separate in-app approval before execution; the emergency stop drops the input session. The input path remains experimental until validated on supported Wayland desktops. The requirements above remain mandatory.
