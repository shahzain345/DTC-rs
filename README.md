# DTC.rs // v1.0

A newer, unofficial but unpatched version of the original [DTC (Discord Token Checker)](https://github.com/RANKTW/Discord-Token-Checker) by **RANKTW** — rewritten from scratch in **Rust** with a native GUI, optimised for speed and efficiency.

---

![DTC.rs Screenshot](assets/screenshot.png)

## What is DTC.rs?

DTC.rs is a high-performance Discord token checker built in Rust using the [GPUI](https://github.com/zed-industries/zed) framework for a fully native desktop experience. It takes the familiar DTC workflow and rebuilds it from the ground up with:

- **Native Rust performance** — no JVM overhead, minimal memory footprint
- **TLS fingerprint emulation** — Chrome 149 / Windows profile via wreq
- **Concurrent checking** — configurable thread pool with semaphore-based concurrency
- **Full GUI** — drag-and-drop tokens/proxies, real-time results table with avatars, configurable filters and outputs

## Features

| Feature | Description |
|---|---|
| **Token Checking** | Validates tokens against Discord's API with proper headers and super-properties |
| **Avatar Display** | Fetches and renders Discord avatars inline in the results table |
| **Filters** | Email verified, phone verified, nitro, MFA, age range, guild/friend counts, username patterns |
| **Match Modes** | ALL (every filter must pass) or ANY (at least one) |
| **Proxy Support** | HTTP/SOCKS5 proxy rotation with drag-and-drop or clipboard input |
| **Proxyless Mode** | Check without proxies when you don't need them |
| **Configurable Outputs** | Save results to custom file paths — worked, matched, locked, invalid |
| **Live Stats** | Real-time counters for matched, valid, locked, invalid, and errors |
| **Persistent Config** | Settings saved to `checker-rs.json` next to the app |

## Checks

- Guild membership and ownership count
- Friend count
- Connected accounts
- Payment sources / billing
- Nitro trial eligibility

## Download

Grab the latest release from the [Releases](https://github.com/shahzain345/DTC-rs/releases) page.

| Platform | Download |
|---|---|
| **macOS** (Apple Silicon / Intel) | `DTC.rs-macos.zip` |
| **Linux** (x86_64) | `DTC.rs-linux.tar.gz` |
| **Windows** (x86_64) | `DTC.rs-windows.zip` |

### macOS

Download `DTC.rs-macos.zip`, unzip it, and move `DTC.rs.app` wherever you like. Double-click to run. Config and output files are saved next to the app.

### Linux

```bash
tar xzf DTC.rs-linux.tar.gz
chmod +x cratex-checker
./cratex-checker
```

### Windows

Unzip `DTC.rs-windows.zip` and run `cratex-checker.exe`.

## Building from Source

### Prerequisites

- **Rust** (stable 1.75+ or nightly) — install via [rustup](https://rustup.rs)
- **Platform-specific dependencies:**

#### macOS

Xcode Command Line Tools (ships with everything GPUI needs):

```bash
xcode-select --install
```

#### Linux (Debian/Ubuntu)

```bash
sudo apt update
sudo apt install -y build-essential pkg-config libssl-dev \
  libx11-dev libxcb1-dev libxkbcommon-dev libxkbcommon-x11-dev \
  libwayland-dev libvulkan-dev libfontconfig1-dev
```

#### Linux (Fedora)

```bash
sudo dnf install -y gcc pkg-config openssl-devel \
  libX11-devel libxcb-devel libxkbcommon-devel libxkbcommon-x11-devel \
  wayland-devel vulkan-loader-devel fontconfig-devel
```

#### Windows

Install [Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/) with the "Desktop development with C++" workload.

### Build Steps

```bash
git clone https://github.com/shahzain345/DTC-rs.git
```

```bash
cd DTC-rs
```

```bash
cargo build --release
```

The binary will be at `target/release/cratex-checker` (or `cratex-checker.exe` on Windows).

### Packaging as .app (macOS only)

After building, create a macOS app bundle:

```bash
mkdir -p "DTC.rs.app/Contents/MacOS" "DTC.rs.app/Contents/Resources"
cp target/release/cratex-checker "DTC.rs.app/Contents/MacOS/"
```

Create `DTC.rs.app/Contents/Info.plist`:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN"
  "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>CFBundleName</key><string>DTC.rs</string>
  <key>CFBundleDisplayName</key><string>DTC.rs</string>
  <key>CFBundleIdentifier</key><string>com.cratex.checker</string>
  <key>CFBundleExecutable</key><string>cratex-checker</string>
  <key>CFBundleVersion</key><string>1.0</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleIconFile</key><string>AppIcon</string>
  <key>NSHighResolutionCapable</key><true/>
</dict>
</plist>
```

Then ad-hoc sign it:

```bash
codesign --force --deep --sign - "DTC.rs.app"
```

## Credits

- **[RANKTW](https://github.com/RANKTW)** — original DTC (Discord Token Checker) in Java
- **[Zed Industries](https://github.com/zed-industries/zed)** — GPUI framework

## Disclaimer

This project is provided for educational purposes only. Use responsibly and in accordance with Discord's Terms of Service. The authors are not responsible for any misuse.

## License

MIT
