# Mac Thermal Monitor

A lightweight, high-performance macOS menubar app written in pure Rust that monitors system SMC thermal metrics and CPU speed limits in real time.

## Features

- ⚪ **Grey Dot Status Indicator**: Displays a clean grey dot (`⚪`) in the macOS menu bar during normal thermal operation.
- 🔴 **Red Dot Alert Indicator**: Automatically triggers a red dot (`🔴`) if any of the following threshold conditions occur:
  - `CPU Thermal level > 110`
  - `GPU Thermal level > 100`
  - `CPU_Speed_Limit < 100` (CPU throttling active)
- 📊 **Real-Time Dropdown Menu**: Clicking the dot displays current system metrics:
  - `CPU Thermal level`
  - `GPU Thermal level`
  - `Fan speed` (RPM)
  - `CPU die temperature` (°C)
  - `GPU die temperature` (°C)
  - `CPU_Speed_Limit` (displayed when throttled `< 100%`)

## Building and Running

### 1. Build the Binary
```bash
cargo build --release
```

### 2. Run with Elevated Privileges
Reading macOS SMC `powermetrics` requires root privileges. Run the compiled binary with `sudo`:
```bash
sudo ./target/release/mac_thermal_monitor
```

## How It Works

- Periodically samples `powermetrics --samplers smc` and `pmset -g thermlog`.
- Evaluates system thermal level, fan RPM, and CPU speed limits every 3 seconds.
- Uses native macOS `NSStatusItem` / `NSMenu` Cocoa bindings in Rust with minimal memory footprint (<5MB RAM).

## Core Functions
pmset -g thermlog
sudo powermetrics --samplers smc (intel)
sudo powermetrics -s thermal -n 1 (apple)

## License

MIT
