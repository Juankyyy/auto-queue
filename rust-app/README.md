# Rust port development

The Rust package lives alongside the existing Python application. It does not replace the launcher or release workflows.

Run from `rust-app/` on Windows x64 with Rustup and the MSVC build tools:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Python CI still runs `py -3.12 -m ruff check .` and `py -3.12 -m pytest tests -q` from the repository root. The tag-triggered release and the manually dispatched Auto Release both package `src/main.py` with `scripts/LoLAutoQueue.spec` into `dist/LoLAutoQueue.exe`. The spec embeds `version.txt` and `assets/` at those same relative paths (including `assets/templates/{accept_btn,logo}.png`, `assets/icons/app_icon.{ico,png}` and `assets/fonts/fa-solid-900.ttf`). The Font Awesome font has the separate attribution documented in the project READMEs.

## Python reference behavior and port decisions

- Python starts disabled. The keyboard-operable frameless UI has Home, Settings and Stats, position restore, ES/EN, a collapsible event log, and a tray menu with enable/disable, settings and quit. Closing goes to the tray by default. A second launch signals the original over localhost TCP port `51237`. Preserve these user functions except for usage statistics; the Rust port will leave `stats.json` alone. The instance transport and GUI layout need not be identical.
- Python takes a desktop screenshot about every 500 ms, matches a grayscale template at 0.85/1.00/1.18, and uses cyan detection only if the PNG is missing or unreadable. A valid template scoring below threshold does not trigger fallback. Calibration waits three seconds, uses cyan and crops ±120 × ±40 pixels clipped to the image. Preserve that flow with a client-only frame. Unlike Python, Rust must revalidate before clicking, omit randomized clicks/delays and avoid retrying the same visible prompt. Preserve a corner failsafe and interruptible waits; Python's continuous mode waits six seconds after a click.
- `src/config_store.py` writes UTF-8 JSON with `delay` (0.5, clamped to 0.1–3), `threshold` (0.8, clamped to 0.50–0.99), `auto_deactivate`, `close_to_tray`, `log_visible` (all `true`), `lang` (`"en"` or `"es"`, default `"en"`) and `pos` (two integer coordinates or `null`). `src/paths.py` uses `~/Documents/LoL Auto Queue`, falling back to the source root or executable directory. Legacy sources are the source root and, for a frozen app, its directory and parent. The legacy `templates/accept_btn.png` migrates to `assets/templates/accept_btn.png` under the profile; a profile override takes priority over the bundled factory PNG. Rust should validate each field independently; a Python conversion error can prevent subsequent fields from loading.
- The READMEs list settings and statistics at the repo root in the tree, but these are legacy locations. The status README label is localized; the active control defaults to English. Python's `SetProcessDpiAwareness(2)` is Per-Monitor v1; the Rust port plans Per-Monitor v2. The build script cited as `build.bat` is under `scripts/`. The existing test suite covers path/JSON migration, settings, localization, scroll behavior, vision, loop interruption/failsafe and usage statistics.

## Python executable baseline

- Existing `dist/LoLAutoQueue.exe`, PE version `0.2.0`: **75,586,515 bytes**. SHA-256: `015D6854B0A3C5C014564EACB1E14C2BC519F93C1E62C9013A73E8562808B1F4`.
- Host: Windows 11 Pro 10.0.26300, Ryzen 5 5600GT, approximately 32 GiB RAM, primary desktop 1920×1080, total desktop 3840×1080. Window DPI was not measured. The existing user instance held port `51237`, so the baseline copy exited before presenting its window. No startup, working-set or idle CPU numbers are available for that binary. Search CPU was also left unmeasured because activating the production binary on an uncontrolled desktop can click.
- Step 07 protocol: use the same Windows host or matched VM and clean test profile for both executables, record DPI and monitor layout, stop any existing instance, and run at least three times under the same conditions. Time process launch to a visible window that responds to `WM_NULL`; sample total working set of the process tree after two seconds, and measure process-tree CPU time divided by elapsed seconds over a fixed interval (report whether normalized to one core). Repeat CPU sampling with search enabled on a controlled desktop, with no matching popup. For end-to-end detection latency, first show a scripted prompt at a known time and record the detection event separately from the configured delay.

## Synthetic vision corpus

`fixtures/vision/cases.json` records expected centers (or absence), per-axis tolerance and the expected bounded calibration crop `[left, top, right, bottom]`. Its cases use synthetic frames built over a procedural background with either the shared factory button or procedural cyan shapes. The separate calibration fixtures described below include an anonymized real Spanish crop and a synthetic English variant. `corrupt.png` is deliberately invalid; `missing.png` does not exist. A filled cyan rectangle is a known Python false positive and an intentional Rust negative. Real prompts at different client sizes, DPI levels and languages remain to be collected. Generate again with `--regenerate` (only when changing the fixture recipes); run the reference from the repo root:

```powershell
py -3.12 rust-app/fixtures/vision/reference.py
```

For the Rust timing, run from `rust-app/`:

```powershell
cargo test --release --locked --target x86_64-pc-windows-msvc --test vision detector_baseline -- --ignored --nocapture
```

Same host as above, OpenCV 5.0.0 with one thread and OpenCL off versus Rust release on one thread. Median of five calls after one warmup; excludes capture, PNG decoding and scale resizing. Rust's first call also prepares the FFT workspace and template spectra; the first 1280×720 and 1920×1080 calls took 24.32 and 67.42 ms respectively on this host.

| Case | Python → Rust center (`—` absent) | Python → Rust best score | Python / Rust median (ms) |
| --- | --- | --- | ---: |
| scale_085_edge | (119, 41) → (119, 41) | 0.999957 → 0.999957 | 13.63 / 4.35 |
| scale_100_client | (640, 358) → (640, 358) | 1.000000 → 1.000000 | 47.27 / 17.07 |
| scale_118_edge | (1755, 1023) → (1755, 1023) | 0.999965 → 0.999966 | 107.73 / 44.94 |
| negative | — → — | 0.249923 → 0.249913 | 13.91 / 4.15 |
| cyan_with_template | — → — | 0.266377 → 0.266376 | 18.61 / 4.25 |
| missing_cyan | (320, 221) → (320, 221) | — | 1.05 / 0.31 |
| corrupt_cyan | (320, 221) → (320, 221) | — | 0.77 / 0.26 |
| cyan_negative | — → — | — | 0.77 / 0.32 |
| cyan_elbow_negative | — → — | — | 0.76 / 0.31 |
| cyan_open_rim_negative | — → — | — | 0.78 / 0.33 |
| cyan_detached_rim_negative | — → — | — | 0.76 / 0.40 |
| cyan_solid_negative | (320, 221) → — | — | 0.78 / 0.46 |
| calibration_edge | (50, 18) → (50, 18) | — | 0.16 / 0.10 |
| too_small | — → — | — | <0.01 / <0.01 |
| blank | — → — | 0.000000 → — | 13.22 / 0.55 |
| factory_cyan | (640, 345) → (640, 345) | — | 2.37 / 0.75 |

`vision::Detector` uses grayscale zero-mean normalized correlation, with FFTs for the cross product and integral images for local variance. It checks the selected score directly in pixel space and keeps the same default threshold as Python. Correlation is undefined for a constant patch, so Rust skips it; a valid template scoring low does not trigger cyan fallback. When no template can be used, the cyan candidate must resemble a thin rim with a contrasting blue or cyan edge linking both ends. The solid fill, open rim and detached edge cases are rejected. The benchmark verifies detector cost on synthetic frames; it does not measure real client capture or end-to-end latency. PNG decoding is provided by `image` with PNG enabled, and `realfft`/`rustfft` handle the transforms; no OpenCV runtime is needed.

`real_calibration_es.png` is an anonymized crop of a user-provided Spanish match prompt; `synthetic_calibration_en.png` and the bundled English template were made by replacing its button text, not captured from an English client. Tests cover calibration, factory matching and negative fixtures with both bundled appearances. On the same host, matching both factory templates at 1920×1080 took 132.34 ms cold and 80.28 ms median over five warm calls. A real English client remains unverified.

With a calibrated template plus both factory templates (nine scaled variants), the release benchmark measured 179.08 ms cold / 126.01 ms median at 1920×1080, with 164.1 MiB working set. This measures the detector process, not total app consumption.

## Rust profile storage

The application can open `data::Store::discover()` and run `migrate_legacy()` before loading the profile. It checks the Python repository root first when the executable is built inside that checkout, then beside the executable and in its parent directory. Tests inject absolute paths in temporary directories with `Store::new`. There is no working-directory fallback.

The caller should display or log `SettingsLoad::diagnostic` when present. The session can use defaults, but saving is rejected until the damaged `config.json` is moved aside. `template_png()` returns the user override (including invalid PNG contents for the detector to diagnose) or the embedded factory image when the override is absent. Both migration and settings saves sync a temporary file in the destination directory before publishing it; migration and the first save never replace an existing file. Do not edit or run Python against an active Rust profile: another writer can change an existing file between validation and replacement.

## Windows capture and input

`platform::windows::Desktop` runs on a single Per-Monitor V2 worker. `capture_client()` finds the visible, unowned top-level `RCLIENT` window of `LeagueClientUx.exe` (the title is not used) and returns a borrowed BGRX frame plus an opaque snapshot with its physical client rectangle, DPI and window/process identity. The origin may be negative. The capture buffer is a reusable top-down GDI DIB and covers only the client area. A desktop `BitBlt` cannot recover pixels behind another window, inside a minimized/cloaked window, or off-screen. The current backend also rejects clients spanning monitors. If GDI fails to yield usable League client frames, evaluate Windows Graphics Capture before replacing it.

`click()` consumes the latest capture snapshot from the same backend instance, checks the primary-monitor corner stop, and revalidates the window identity, rectangle, monitor, DPI, occlusion and target hit. It skips a clipped cursor, active mouse capture, a pressed mouse button and window move/menu states. It queues an absolute move and primary-button press/release via one `SendInput` call; Windows can still change focus or window state between validation and dispatch, and successful dispatch does not confirm acceptance by the server. When the engine is connected, it should re-detect the prompt on a new capture after the acceptance delay and pass that snapshot to `click()`. The current executable does not start capture or input.

Run from `rust-app/` on an interactive Windows desktop. The test window has a painted two-color client area and deliberately uses a League-like title. The default test command does not inject input; `LOLAQ_TEST_INPUT=1` opts into one click per monitor, on the test process's own window only.

```powershell
cargo test --locked --target x86_64-pc-windows-msvc controlled_windows_desktop -- --ignored --nocapture
$env:LOLAQ_TEST_INPUT = '1'
cargo test --locked --target x86_64-pc-windows-msvc controlled_windows_desktop -- --ignored --nocapture
Remove-Item Env:LOLAQ_TEST_INPUT
```

On the baseline host, the controlled window captured correctly at `(90, 90)` and `(-1830, 90)` on the primary and left-hand secondary monitors. At 96 DPI (100%) both received down/up at the expected client pixel `(123, 53)`. A covered, moved, minimized, hidden or closed target was rejected. Pure coordinate tests cover 96/120/144 DPI (100%/125%/150%) and screen edges; both physical monitors were at 100%, so repeat the interactive test at actual 125% and 150% when available. The app manifest was extracted from the release PE with `mt.exe` and declares `PerMonitorV2`. Live League client pixels and acceptance remain to be validated after engine integration.

## Session worker

The Windows entry point for the desktop layer is `engine::Session::start(store, settings, wake)`. Load and migrate the profile before starting; report any settings diagnostic to the user. The worker starts inactive, accepts typed commands and delivers state/operation events; `wake` schedules event handling on the desktop thread. Configuration persistence is owned by the caller, while the worker owns calibration writes. Keep the session alive when recreating the window. To exit, call `shutdown()` to cancel and join the worker; dropping the session also joins it.

A visible prompt must be detected again in a fresh capture of the same client geometry before input can be attempted. After an attempt, the worker must see a usable frame without the prompt before trying another one. `ClickSent` reports input dispatch, not server acceptance. Calibration stops search, waits three seconds, and publishes a validated crop as an atomic PNG replacement before rebuilding detector state. Canceling during the countdown leaves the previous template intact.

Engine tests use a fake desktop and clock. The calibration persistence test uses a synthetic frame and a temporary profile. These automated tests do not open or interact with the League client.

## Desktop preview

Use a separate profile while the Python app and Rust preview coexist. Do not activate both at once. Run from `rust-app/`:

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc
$profile = Join-Path $env:TEMP ("LoLAutoQueue-Rust-" + [guid]::NewGuid())
.\target\x86_64-pc-windows-msvc\release\LoLAutoQueue.exe --profile-dir $profile
```

Without `--profile-dir`, the app uses the standard `Store` discovery and migration. An explicit absolute profile path skips legacy migration. Positions remain physical pixels in `config.json`, and the window uses the default placement if it cannot leave a reachable header on a connected display. Settings save on a worker; the session remains alive when its window closes to the tray. The bot always starts inactive.

The integrated preview passed desktop checks on Windows 11 build 26300 without the League client: restore the minimized first instance, repeatedly reopen from the tray, close while minimized, exit while hidden, and use the native accessibility controls to focus, activate and stop the bot, cancel calibration, and switch languages. A window moved to `(-1800, 150)` restored there after restarting with a temporary profile; both monitors ran at 96 DPI. Placement tests cover 125% and 150% header bounds and disconnected monitors; a physical mixed-DPI desktop was not tested.

The UI uses published egui and AccessKit for Windows accessibility and the FastFrame titlebar for drag, resize and caption controls. For FastFrame's bundled theme files and icons, see the upstream [FastFrame UI NOTICE](https://github.com/crmne/fastframe/blob/v0.20.0/crates/fastframe-ui/NOTICE) (gpui-kit/Apache-2.0, shadcn/ui/MIT, Lucide/ISC and Feather/MIT).

The Windows dependency graph uses GPL-3.0-compatible code licenses; `option-ext` is MPL-2.0 without the Exhibit B secondary-license restriction. Font assets retain their respective SIL OFL and Ubuntu Font licenses. The distributable's attribution and license texts are checked during packaging.

## FastFrame desktop probe

The Windows-only example checks window recreation, tray events, renderer selection, and session-local second launches without starting the queue engine or opening a user profile.

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc --example fastframe_probe
.\target\x86_64-pc-windows-msvc\release\examples\fastframe_probe.exe
```

Close with **X**, reopen from the notification area, and repeat. Minimize and run the EXE again, then repeat with the window visible and with it closed to the tray. The window counter should increase only after reopening from the tray. Try **Exit probe** from the window and from the tray while hidden. The console reports the renderer and scale for each window and the adapter for DX12.

Launching with `--software-only` asks OpenGL for a nonaccelerated configuration and restricts DX12 to a compatible CPU adapter. This can exercise Windows' WARP renderer on a development machine without changing the installed display drivers. It does not establish compatibility with a fresh Windows installation.

The Windows app and probe lock FastFrame to `v0.20.0` and use the published egui and eframe `0.38.1`, winit `0.30.13`, tray-icon `0.27.0`, and wgpu `30.0.2`. The local toolchain is Rust `1.99.1` MSVC x64. No fork is used.

On Windows 11 Pro build 26300 at 100% DPI, the default probe selected OpenGL. With `--software-only`, FastFrame fell back to DX12 and selected Microsoft Basic Render Driver (WARP, `10.0.26100.10248`). Separate desktop smoke runs verified a second launch with the window visible, minimized, and hidden; three window recreations; keyboard exit with OpenGL; and exit through the native tray menu while hidden with WARP. The smoke runs drove the probe's native window and tray messages. Windows 10 and a clean Windows installation have not been verified.

## Windows release build and validation

Build from `rust-app/` with the Windows SDK and MSVC toolchain installed. The release binary is a Windows GUI executable, embeds the PE icon and Per-Monitor V2 manifest, and reads its product and file versions from the repository's `version.txt`. Cargo links the MSVC CRT statically for the Windows x64 target.

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc
./stage-artifact.ps1
```

The staging script copies `LoLAutoQueue.exe` and the attribution files to `target/windows-x64/`, which Rust CI uploads as a build artifact. Production release workflows still package Python.

### Local package results

- `LoLAutoQueue.exe`: **18,777,088 bytes**, compared with **75,586,515 bytes** for the existing Python EXE of the same version (`0.2.0`), about 75% smaller. The PE is x64 GUI and contains both the icon and DPI manifest; its direct imports are Windows components (no Python, OpenCV, WebView, or standalone MSVC CRT).
- Baseline host, Windows 11 26300, 96 DPI, three interleaved runs with fresh profiles and both bots inactive: median **2,516 ms Python / 281 ms Rust** from launch to a visible window responsive to `WM_NULL`. After two seconds the median process-tree working sets were **74.9 / 78.9 MiB**, and private committed memory was **396.7 / 73.2 MiB**. Rust used about 4 MiB more resident memory while committing much less private memory. Median CPU over twenty seconds was **0.00% for both** visible and in the tray, measured as a percentage of one core. Individual runs had small nonzero samples, so the median is not a claim of zero idle CPU.
- The release detector maintained all expected corpus results. The medians for the three positive input sizes were **6.71 ms**, **25.04 ms**, and **61.66 ms** respectively, below the corresponding Python detector medians above. These are detector-only measurements.

Live result and unverified scenarios:

- The user confirmed on the actual Spanish League client that calibration saved the template, the bot sent the accept click, the client accepted the match without manual input, and the bot auto-deactivated. This is one successful live scenario; exact end-to-end latency was not measured.
- The user also confirmed that the application works with the real League client on a secondary monitor. The tested scale and detailed sequence were not recorded.
- At the owner's request, no further checks will be made for full-application search CPU, continuous mode, or a real English prompt. Full-application search CPU and these real-client scenarios remain unverified.
- Secondary-monitor scenarios at other scales, a covered or minimized client, and deactivation during the delay remain unverified on the real client. Deterministic tests cover related cancellation, occlusion and cooldown behavior but do not substitute for live verification.
- Windows 10 was not tested. The owner also chose not to perform the clean-Windows or VM test, so portability and WARP operation in that environment remain unverified.
- The owner accepted these remaining validation gaps and considers step 07 complete.

The detector fixture tests and local software-rendering probe do not replace those checks.

### Controlled detector CPU comparison

On the baseline Windows host, the two detector implementations processed the same 1280×720 image formed by tiling the synthetic negative fixture. Each scan used a threshold of 0.80, followed by a 500 ms wait; each configuration ran three ten-second samples after warmup. OpenCV used one thread and OpenCL was disabled. Process CPU time divided by elapsed wall time, expressed as a percentage of one core, was:

| Configuration | Median CPU | Scans per sample |
| --- | ---: | ---: |
| Python matching logic, one Spanish template at three scales | 8.81% | 19 |
| Rust, Spanish and synthetic English factory templates | 5.73% | 19 |
| Rust, calibrated template plus both factory templates | 8.15% | 19 |

This compares the isolated matching logic only. The Python script reproduces the matching operations from `src/bot.py` without importing it, creating a bot, capturing the desktop or sending input. The Rust benchmark calls `Detector` directly. Neither includes UI, capture, process startup or an actual League client; the result must not be presented as full application search CPU.

```powershell
python -B rust-app/fixtures/vision/search_cpu.py
cargo test --release --locked --offline --manifest-path rust-app/Cargo.toml --target x86_64-pc-windows-msvc --test vision synthetic_search_cpu -- --ignored --nocapture
```
