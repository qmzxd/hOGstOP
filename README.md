# hOGstOP
Lightweight Windows utility that monitors processes and trims RAM usage automatically.

## Features
- Real-time process monitoring and memory optimization
- System tray mode (`--tray`) with optional Windows startup integration
- Standalone single-file executable (auto-generates `config.json` on first launch)

## Quick Start
1. Download `hogstop.exe` from the [Releases](../../releases) page.
2. Run `hogstop.exe` (if Windows SmartScreen shows a prompt, click **More info** → **Run anyway**).

## Build from Source
```bash
cargo build --release
