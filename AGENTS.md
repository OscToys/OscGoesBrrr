# OscGoesBrrr

## Rust development

- Run Cargo from the repository root, which is also the OGB app package. The release tool in `tools/release/` selects versions and publishes update manifests.
- Use `cargo check --locked` for quick compiler feedback. Run `cargo test --locked --workspace` and `cargo fmt --all -- --check` for verification.
- For a runnable Windows dev build, use `cargo rustc --locked -p osc-goes-brrr --bin ogb-native -- -C linker=rust-lld`. Keep incremental compilation enabled and reuse the build cache.
- Leave `target/debug/ogb-copy.exe` to the desktop launcher. It copies `ogb-native.exe` before running it.
- Run `target/debug/ogb-native.exe` directly after building with LLD. Pass `--smoke-test` for a hidden startup check with temporary settings.
- Keep build and test consoles hidden on Windows. Use `Start-Process -WindowStyle Hidden` with redirected output and check the exit code.
- Build release binaries and installers only when requested or needed to verify a release-specific change.

## Settings and UI

- Coordinate JSON migrations in `src/config.rs` and keep each plugin's settings and migrations in its own module under `src/plugins/`. Preserve unknown plugin data and existing settings paths. Validate before saving, back up migrations, and surface errors without overwriting invalid files. See `src/storage.rs` for document handling.
- Keep each plugin's GPUI editors beside its implementation in `src/plugins/<name>/ui.rs` or `src/plugins/<name>/ui/`. Reuse the shared controls in `src/ui/components/` and link layout in `src/ui/links.rs`. Update corresponding files in `assets/locales/en/` and `assets/locales/ja/` together.
- Preserve the settings and routing fixtures in `tests/fixtures/`. For historical visual comparisons, check out revision `9035252` in a separate directory and keep the scenario IDs in `src/ui/preview.rs` stable.
