# Save Editor · RPG Maker

Install Node.js 22.12+ and the [Tauri v2 desktop prerequisites](https://v2.tauri.app/start/prerequisites/) for your platform. From the repository root:

```sh
npm ci
npm run tauri dev
```

Open a save with **Ctrl/Cmd+O** or drop it anywhere on the window. **Ctrl/Cmd+S** saves in place. The desktop app creates a sibling `filename.<unix-nanoseconds>.bak` before replacing the original. **Restore from Backup** lists this save's timestamped backups and `filename.bak`, newest first. Restoring also backs up the current on-disk file. Close the game while editing to avoid simultaneous writes.

The editor supports `.rmmzsave`, `.rpgsave`, `.rvdata2`, `.rvdata`, `.rxdata` and `.lsd`. Game database labels are optional. Keep saves in their usual game directory for automatic discovery.

The raw inspector uses JSON values, including quotes for strings. Ruby classes and references are structural; edit values in place. LCF chunks are presented as byte arrays. Use the other tabs for numeric edits that require engine-specific encoding.

## Checks and builds

Download Windows and Linux builds from [GitHub Actions](https://github.com/Gakomi/EditTheSaveRPGMaker/actions/workflows/release.yml). Open a successful run and choose **desktop-Windows-x64** or **desktop-Linux-x64** under **Artifacts**. Builds run on every push to `main` and can also be started manually.

See [BUILD.md](BUILD.md) for CachyOS/Arch and Windows 10/11 prerequisites, distribution packages and tag-based releases.

```sh
npm run build
cargo check --features desktop
cargo test
npm run tauri build -- --no-bundle
```

`npm run dev` alone serves a browser preview. Browser file inputs cannot access sibling game data or overwrite the original save, so this mode downloads a copy. The desktop app runs the native Rust commands.

The preview loads a generated WebAssembly copy of the Rust library from `src/browser/`. After changing parsers, regenerate it with:

```sh
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
npm run build:browser-core
```
