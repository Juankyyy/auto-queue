# Rust port development

The Rust package lives alongside the existing Python application. It does not replace the launcher or release workflows.

Run from `rust-app/` on Windows x64 with Rustup and the MSVC build tools:

```powershell
cargo fmt --all -- --check
cargo clippy --locked --target x86_64-pc-windows-msvc --all-targets -- -D warnings
cargo test --locked --target x86_64-pc-windows-msvc
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Python CI still runs `py -3.12 -m ruff check .` and `py -3.12 -m pytest tests -q` from the repository root. The tag-triggered release and the manually dispatched Auto Release both package `src/main.py` with `scripts/LoLAutoQueue.spec` into `dist/LoLAutoQueue.exe`. The spec embeds `version.txt` and `assets/` at those same relative paths (including `assets/templates/{accept_btn,logo}.png`, `assets/icons/app_icon.{ico,png}` and `assets/fonts/fa-solid-900.ttf`). The Font Awesome font has the separate attribution documented in the project READMEs; the initial Rust crate has no third-party dependencies.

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

`fixtures/vision/cases.json` records expected centers (or absence), per-axis tolerance and the expected bounded calibration crop `[left, top, right, bottom]`. Every PNG is synthetic, built over a procedural background with either the shared factory button or procedural cyan shapes. There are no live captures. `corrupt.png` is deliberately invalid; `missing.png` does not exist. A filled cyan rectangle is a known Python false positive and an intentional Rust negative. Real prompts at different client sizes, DPI levels and languages remain to be collected. Generate again with `--regenerate` (only when changing the fixture recipes); run the reference from the repo root:

```powershell
py -3.12 rust-app/fixtures/vision/reference.py
```

OpenCV 5.0.0, single thread, OpenCL disabled. One warmup and median of five detector calls per frame; excludes screenshot acquisition and decoding. The declared centers matched Python for all positives; the known solid cyan false positive was `(320, 221)`.

| Case | Python best score | Median (ms) |
| --- | ---: | ---: |
| scale_085_edge | 0.999957 | 24.39 |
| scale_100_client | 1.000000 | 75.13 |
| scale_118_edge | 0.999965 | 155.39 |
| negative | 0.249923 | 20.56 |
| cyan_with_template | 0.266377 | 21.91 |
| missing_cyan | — | 1.33 |
| corrupt_cyan | — | 0.91 |
| cyan_negative | — | 1.29 |
| cyan_solid_negative | — | 1.43 |
| calibration_edge | — | 0.21 |
| too_small | — | 0.01 |
| blank | 0.000000 | 19.81 |

## Rust profile storage

The application can open `data::Store::discover()` and run `migrate_legacy()` before loading the profile. It checks the Python repository root first when the executable is built inside that checkout, then beside the executable and in its parent directory. Tests inject absolute paths in temporary directories with `Store::new`. There is no working-directory fallback.

The caller should display or log `SettingsLoad::diagnostic` when present. The session can use defaults, but saving is rejected until the damaged `config.json` is moved aside. `template_png()` returns the user override (including invalid PNG contents for the detector to diagnose) or the embedded factory image when the override is absent. Both migration and settings saves sync a temporary file in the destination directory before publishing it; migration and the first save never replace an existing file. Do not edit or run Python against an active Rust profile: another writer can change an existing file between validation and replacement.
