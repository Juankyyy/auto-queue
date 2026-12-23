<p align="center">🌐 <a href="README.es.md"><strong>Leer en español</strong></a></p>

<p align="center"><img src="assets/templates/logo.png" alt="LoL Auto Queue" width="160" /></p>

# LoL Auto Queue

A Windows desktop application that detects and accepts a League of Legends match prompt when you explicitly enable the bot.

> **Responsible use:** use this only for short absences and be ready to play when a match starts. Automating game clients may conflict with Riot Games' terms. Use at your own risk.

## Installation and requirements

Download `LoLAutoQueue.exe` from a project release and run it on Windows 10 or 11, x64. Python, OpenCV and WebView are not required. Windows 10 and a clean Windows installation have not yet been tested. The bot always starts disabled.

The application needs a visible League client on a single monitor. Its desktop capture cannot see through covering windows or capture a minimized, hidden, clipped or off-screen client. Do not run another auto-accept bot simultaneously.

## Usage

1. Start the application and enable the bot.
2. Start a queue in League of Legends, leaving the client visible.
3. The app detects the match prompt and sends the accept click. It cannot guarantee that the server accepted the match.
4. If detection needs adjustment, open Settings and start calibration while a prompt is available; the capture occurs after a three-second countdown.

Home shows the current state and a collapsible event log. Settings provide a 0.1–3 second delay, a 50–99% detection threshold, automatic deactivation or continuous mode, calibration, language and close-to-tray options. The notification-area menu can show the window, change the bot state, open settings or exit. A second launch restores the existing instance. Moving the pointer to the primary monitor's corner stops the bot.

The factory English template is synthetic and has not been validated against a real English client. For validation results and other limitations, see [development and validation](RUST_DEVELOPMENT.md).

## Data and migration

Settings and the calibrated template live in `Documents/LoL Auto Queue` under your user profile; if that location is unavailable, the executable directory is used. Existing Python settings and legacy templates are migrated without overwriting existing destination files. A damaged settings file is not silently overwritten. `stats.json` and its history are not read, changed or removed; this version has no statistics screen.

To return to the Python version, stop the Rust app, restore a previously downloaded Python `LoLAutoQueue.exe` and launch it instead. Back up your profile first; do not run both versions concurrently. The Python source remains available in the Git history.

## Development

Install a Rust stable MSVC toolchain, Windows SDK and Visual C++ build tools, then run from the repository root:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
./stage-artifact.ps1
```

The executable and third-party notices are staged in `target/windows-x64/`. The manual release workflow publishes `LoLAutoQueue.exe` and a separate archive of license notices. `version.txt` supplies the executable version. See [development and validation](RUST_DEVELOPMENT.md) for fixtures, desktop probes and historical measurements.

## License

GPL-3.0; see [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md). League of Legends and Riot Games are trademarks of their respective owners. This project is independent.
