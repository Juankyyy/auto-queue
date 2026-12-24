<p align="center"><img src="assets/templates/logo.png" alt="LoL Auto Queue" width="160" /></p>

<h1 align="center">LoL Auto Queue</h1>

<p align="center"><strong>Ready for the match, even when you step away.</strong></p>

<p align="center">
  <a href="https://github.com/Juankyyy/auto-queue/releases/latest"><img src="https://img.shields.io/github/v/release/Juankyyy/auto-queue?label=latest%20release" alt="Latest release" /></a>
  <img src="https://img.shields.io/badge/platform-Windows%2010%2F11%20x64-0078D6" alt="Platform: Windows 10/11 x64" />
  <a href="https://www.rust-lang.org/"><img src="https://img.shields.io/badge/built%20with-Rust-DEA584" alt="Built with Rust" /></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-GPL--3.0-blue" alt="License: GPL-3.0" /></a>
</p>

LoL Auto Queue is a Windows desktop app that detects the League of Legends match prompt and sends an accept click when you enable the bot. Start a queue, keep the client visible, and take a short break without having to watch the screen the whole time.

> **Responsible use:** Stay available to play when a match starts. Automating game clients may conflict with Riot Games' terms; use this project at your own risk.

## ✨ Features

- **Explicit control:** The bot always starts disabled. Start or stop it from the app or notification-area menu; activating it leaves the window as it is.
- **A fresh check before clicking:** After the configured delay, the app captures the client again and checks that the prompt is still there before sending a click.
- **Single match or continuous mode:** Choose the mode in Settings. Stop after sending an accept click, or keep searching. In continuous mode, the app waits for the current prompt to disappear before trying again.
- **Adjustable detection:** Set an acceptance delay from 0.1 to 3 seconds and a detection threshold from 50% to 99%. Calibrate against a visible match prompt when needed; canceling the countdown keeps your existing template.
- **Tray controls:** Show the window, change the bot state, open Settings or exit from the notification area. Launching the app again restores the existing instance.
- **Optional tray-only start:** Launch with `--start-hidden` to start directly in the notification area without opening the graphical window. The bot still starts disabled; if the tray is unavailable, the window opens instead.
- **Start with Windows:** Enable this in Settings to launch in the notification area when the current user signs in. The bot remains disabled until you start it. If you move the executable or change profiles, enable the option again to update the startup entry.
- **Emergency stop:** Move the pointer to a corner of the primary monitor to stop the bot.
- **Clear status:** Home and the tray show when the bot is waiting for a match prompt or has stopped because the client closed. Settings includes an optional session event log, which records capture problems; disabling it stops recording new events.
- **English and Spanish:** Switch the interface language in Settings. The app version is visible in the window header.
- **Rebuilt in Rust:** The app uses native Windows capture and input without requiring Python, OpenCV or WebView. In one local build, the executable was about 75% smaller than the Python baseline; sizes can vary between builds.

## 🚀 Getting started

### 1. Download

Download `LoLAutoQueue.exe` from the [latest release](https://github.com/Juankyyy/auto-queue/releases/latest) and run it on **Windows 10 or 11, x64**. Windows 10 and a clean Windows installation have not yet been tested.

### 2. Start the bot and join a queue

Open LoL Auto Queue and select **Start bot**. Join a queue in League of Legends and leave the client visible and unobstructed on a single monitor. The bot starts disabled each time you launch the app.

### 3. Let it detect the prompt

When a match prompt appears, the app checks it again after the configured delay and sends the accept click. A sent click does not guarantee that the server accepted the match. By default, the bot stops after sending it; select continuous mode in Settings to keep searching.

### 4. Adjust detection if needed

In **Detection**, select **Calibrate** while a match prompt is available. The app minimizes and captures the visible prompt after a three-second countdown. You can cancel during the countdown to keep your existing template. The result and any retry instructions are shown in Detection. You can also adjust the acceptance delay and, under **Advanced**, the detection threshold.

## ⚙️ How it works

The app captures the visible League client area and looks for the accept button using recognition templates. It verifies the prompt in a fresh capture before sending Windows input, and checks that the target window is suitable for a click.

If the League client is closed, the bot stops automatically. When the client is open but cannot be captured, the optional event log records it; the Home screen continues to show that the bot is waiting.

Desktop capture cannot see through other windows or recover a minimized, hidden, clipped or off-screen client. The client must fit on one monitor; a secondary monitor is supported. Do not run another auto-accept bot at the same time.

The Spanish client has been tested in one real match-acceptance scenario, and operation on a secondary monitor has also been confirmed. The bundled English template is synthetic and has not been validated against a real English client. Continuous mode and other real-client scenarios remain unverified. See [development and validation](RUST_DEVELOPMENT.md) for details.

## 🔐 Your data and migration

- Settings and calibrated templates are stored locally in `Documents/LoL Auto Queue` under your user profile. If that location is unavailable, the app uses the executable directory.
- Existing Python settings and legacy templates can migrate without overwriting destination files. A damaged settings file is not silently overwritten.
- The Rust app does not have a statistics screen. Existing `stats.json` history is not read, modified or deleted.
- To return to Python, stop the Rust app and run a previously downloaded Python `LoLAutoQueue.exe`. Back up your profile first and do not run both versions at the same time. The Python source remains in Git history.

## ❓ FAQ & troubleshooting

**The prompt was not detected.** Make sure the client is visible, unobstructed, fully on-screen and contained within one monitor. Enable and check the event log in Settings, and try calibration or adjust the detection threshold. The factory English template has not been tested against a real English client.

**Can the app accept a match while the client is minimized or covered?** No. The app uses desktop capture and needs to see the client.

**How do I stop the bot?** Use **Stop bot**, change its state from the notification-area menu, or move the pointer to a corner of the primary monitor for an emergency stop.

**How do I close the app completely?** Choose **Exit** from the notification-area menu. Depending on your settings, closing the window may leave the app running in the tray.

**Can the app guarantee that a match was accepted?** No. It reports sending the click, not confirmation from the game server.

**Will using it lead to a ban?** We cannot guarantee that it complies with Riot Games' terms or predict enforcement. Use it at your own risk.

## 🛠️ For developers

Install a Rust stable MSVC toolchain, the Windows SDK and Visual C++ build tools. From the repository root:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
./stage-artifact.ps1
```

The executable and third-party notices are staged in `target/windows-x64/`. The manual release workflow publishes `LoLAutoQueue.exe` and a separate archive of license notices. `version.txt` supplies the executable version. See [development and validation](RUST_DEVELOPMENT.md) for architecture, fixtures, desktop probes, measurements and validation limits.

## 🤝 Contributing

Bug reports and ideas are welcome in [Issues](https://github.com/Juankyyy/auto-queue/issues). Please include relevant reproduction steps and environment details when reporting a problem.

## 📄 License

[GPL-3.0](LICENSE); see also [NOTICE.md](NOTICE.md) for third-party notices. League of Legends and Riot Games are trademarks of their respective owners. This project is independent.
