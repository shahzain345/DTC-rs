# DTC.rs // v1.0

A newer, unofficial but unpatched version of the original [DTC (Discord Token Checker)](https://github.com/RANKTW/Discord-Token-Checker) by **RANKTW** — rewritten from scratch in **Rust** with a native GUI, optimised for speed and efficiency.

---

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

## Screenshots

*Coming soon*

## Download

Grab the latest release from the [Releases](https://github.com/shahzain345/DTC-rs/releases) page.

### macOS

Download `DTC.rs.app`, place it wherever you like, and double-click to run. Config and output files are saved next to the app.

## Building from Source

### Requirements

- Rust 1.75+ (nightly recommended for GPUI)
- macOS 13+ / Windows 10+ / Linux (X11)

```bash
git clone https://github.com/shahzain345/DTC-rs.git
cd DTC-rs
cargo build --release
```

The binary will be at `target/release/cratex-checker`.

## Credits

- **[RANKTW](https://github.com/RANKTW)** — original DTC (Discord Token Checker) in Java
- **[Zed Industries](https://github.com/zed-industries/zed)** — GPUI framework

## Disclaimer

This project is provided for educational purposes only. Use responsibly and in accordance with Discord's Terms of Service. The authors are not responsible for any misuse.

## License

MIT
