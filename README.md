# OscGoesBrrr

OscGoesBrrr connects VRChat, system audio and other inputs to Intiface devices. The desktop app uses Rust and GPUI.

[Downloads and documentation](https://osc.toys/)

## Workspace

- The root package contains the [app source](src/), [embedded assets](assets/), and [compatibility fixtures](tests/fixtures/).
- [tools/release](tools/release/) selects release versions from Git history and generates the update feeds.
- [packaging](packaging/) contains the Windows installer, Linux AppImage and macOS bundle resources.

## Development

Install stable Rust and the platform build tools. On Windows use the MSVC toolchain and Windows SDK. On macOS install the Xcode command line tools. The [desktop workflow](.github/workflows/deploy.yml) lists the Ubuntu packages.

Run these commands from the repository root. Cargo builds and runs the desktop app by default.

| Task | Command |
| --- | --- |
| Run the app | `cargo run --locked` |
| Check without linking | `cargo check --locked` |
| Run app and release tests | `cargo test --locked --workspace` |
| Check formatting | `cargo fmt --all -- --check` |
| Build a release | `cargo build --locked --release` |

Cargo writes `ogb-native` to `target/debug/` or `target/release/`, with an `.exe` suffix on Windows. Debug builds are incremental with assertions enabled and debug symbols off. Release builds use `opt-level = "s"`. Windows x64 MSVC uses Rust's bundled LLD linker.

Run `cargo run --locked -- --smoke-test` to open a hidden window with temporary settings and no device connections. Add `--features preview` before the second `--` to render mock scenes to `target/native-*.png`. Both need a graphics session. Set `OGB_PREVIEW_CASES` to a comma-separated list of [scene IDs](src/ui/preview.rs) to select specific screenshots.

## Settings

The app reads `config.json` and `backendData.json` in the existing formats. Older settings are backed up before migration. Invalid files are left intact.

| System | Directory |
| --- | --- |
| Windows | `%APPDATA%\OscGoesBrrr` |
| macOS | `~/Library/Application Support/OscGoesBrrr` |
| Linux | `$XDG_CONFIG_HOME/OscGoesBrrr` or `~/.config/OscGoesBrrr` |

Pass `--portable` or use an executable name containing `-portable` to store settings in `ogb-portable-data` beside the executable. The language override lives in `native-language`. Type `dev` outside an input to show the file controls.

## Releases

Running the Desktop workflow manually builds artifacts in `target/bundle/` without publishing. Pushes to `main` and `beta` produce stable and beta releases respectively. The release tool validates the published assets before updating both feeds.

Only builds compiled with `OGB_RELEASE_VERSION` check for updates. Installed Windows builds run the setup executable. Portable Windows builds and unpacked Linux builds link to the download. Linux AppImages and writable macOS app bundles update in place. On macOS, move the app out of the disk image before updating. Intel builds running under Rosetta offer the Apple Silicon version even at the same version number.

Linux ships as a single x64 AppImage. Make it executable with `chmod +x` before running it. The updater replaces the AppImage at its original path, preserving its filename and permissions. Portable settings live beside the AppImage.

To package a Linux release locally, run `VERSION=2.2.0 bash packaging/linux/package.sh` after the release build, using the same version you set for `OGB_RELEASE_VERSION`. The script downloads checksum-pinned packaging tools and writes the AppImage to `target/bundle/`. It bundles ALSA, PipeWire, OpenSSL and XKB client libraries. Graphics drivers and audio services come from the host.

To match CI, install NSIS 3.13 with `choco upgrade nsis.install --version=3.13.0 --allow-downgrade -y`. After the release build, run `makensis /DVERSION=2.2.0 packaging/windows/installer.nsi` using the same version as `OGB_RELEASE_VERSION`. The installer is written to `target/release/OscGoesBrrr-setup.exe`. For a portable build, copy `target/release/ogb-native.exe` to `OscGoesBrrr-windows-portable-2.2.0.exe`.

## License

Copyright © 2026 Senky and Contributors. Source files are licensed under the [GNU General Public License v3.0](LICENSE) unless otherwise noted.

The `fa*` icons in [assets/icons](assets/icons/) use recolored paths from [Font Awesome Free](https://fontawesome.com/license/free) by Fonticons, Inc., under [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/). The `mui*` icons use adapted Material UI paths under the [MIT license](assets/icons/MUI-LICENSE.txt).
