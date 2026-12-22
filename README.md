# cosmic-ext-applet-dae

Native COSMIC panel applet for monitoring and controlling [`dae`](https://github.com/daeuniverse/dae) (2.1+) and compatible engines (`honk`) over the `daeuniverse/native` v1 HTTP API.

## Screenshots

| Dashboard | Policy Groups | Settings |
| :---: | :---: | :---: |
| ![Dashboard](resources/screenshots/dashboard.jpg) | ![Policy Groups](resources/screenshots/groups.jpg) | ![Settings](resources/screenshots/settings.jpg) |

## Credits & License

Licensed under `GPL-3.0-only`. See [LICENSE](LICENSE).

Widget layout and dashboard ideas are inspired by [Zakkaus/doona](https://github.com/Zakkaus/doona). This project is a clean-room implementation in Rust + `libcosmic` and does not copy AGPL code or assets from `doona`.

## Features

- Adaptive panel indicator (symbolic icon + status tint, configurable: Speed / Active node / Icon only)
- Download / Upload live rates, session totals, and native `canvas` sparklines
- Engine resources (`CPU %`, RSS, cgroup, eBPF memory, OOM events)
- Policy groups with active node latency, pin/override (`PUT /api/v1/groups/{id}/selection`), and reset to auto
- Node availability counters (`Available / Unavailable / Unknown`)
- Outbound traffic share and error counts
- Subscription providers status and refresh (`POST /api/v1/providers/{id}/refresh`)
- Live warning/error notices via SSE (`/api/v1/logs?level=warn`)
- Quick reload (`POST /api/v1/operations/reload`), open Web UI (`doona`), and in-popup settings
- Modular widget toggles (disabled widgets skip their extra API requests)

## Requirements

- `dae` 2.1.2+ (or compatible `daeuniverse/native` v1 engine) with `api.enabled: true`
- Build deps: `cargo`, `rustc` (edition 2024), `just`, `mold`, `pkgconf`, `wayland`, `libxkbcommon`, `dbus`

## Build & Install

```fish
# Release build
just build-release

# Install for current user
just prefix=$HOME/.local install

# Tests & clippy
just test
just check
```

Add **dae Monitor** via COSMIC Settings → Desktop → Panel → Applets.

## Packaging

- AUR template: [packaging/aur/PKGBUILD](packaging/aur/PKGBUILD) (run `updpkgsums` after tagging a release)
- Flatpak / COSMIC Store manifest: [packaging/flatpak/io.github.wolfeg.CosmicExtAppletDae.json](packaging/flatpak/io.github.wolfeg.CosmicExtAppletDae.json) (COSMIC applets are published via [`pop-os/cosmic-flatpak`](https://github.com/pop-os/cosmic-flatpak))
  - For offline Flatpak builds, generate vendored cargo sources first:
    `flatpak-cargo-generator.py Cargo.lock -o packaging/flatpak/cargo-sources.json`
    and add `"cargo-sources.json"` to `sources` in the manifest.
- Desktop entry includes `X-CosmicApplet=true`, and AppStream metainfo declares `<provides><id>com.system76.CosmicApplet</id></provides>`.

## Security Note

If you connect to a remote `dae`/`honk` API, prefer `https://` and pass the bearer token via the `DAE_API_TOKEN` environment variable rather than storing it in `cosmic-config` (plaintext file).
