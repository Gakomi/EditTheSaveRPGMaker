# Building Edit the Save RPG Maker

These instructions build **x86-64** applications. Run commands from the repository root, which contains `package.json`, `Cargo.lock` and the Cargo workspace. Build on the target operating system. The app embeds the Vite frontend; users do not need Node.js or Rust.

Use Node.js 24 LTS, npm, stable Rust (1.94 or newer), and Tauri CLI 2.13.1. The first build needs internet access for package downloads and Tauri's bundling tools. Keep `Cargo.lock`, `package-lock.json`, the icons, `src/browser/`, the test fixtures and `reference/samples/` in the checkout.

## CachyOS / Arch Linux

Install the native compiler, GTK 3, WebKitGTK **4.1**, TLS, icon and packaging dependencies:

```sh
sudo pacman -Syu --needed base-devel git curl wget file pkgconf openssl \
  webkit2gtk-4.1 gtk3 librsvg libayatana-appindicator xdg-utils \
  patchelf fuse2 nodejs-lts-krypton npm rustup
rustup default stable
rustup update stable
```

`rustup` provides `rustc` and `cargo`. If you already use Arch's `rust` package, keep it and omit `rustup` and the two `rustup` commands. They are alternative providers. Likewise, keep an existing compatible Node.js installation instead of installing a second provider.

```sh
export PATH="$HOME/.cargo/bin:$PATH"
cargo install tauri-cli --version '=2.13.1' --locked
npm ci
cargo test --locked
cargo check --locked --features desktop
NO_STRIP=1 APPIMAGE_EXTRACT_AND_RUN=1 cargo tauri build
```

`NO_STRIP=1` avoids stripping newer system libraries with linuxdeploy's bundled tools. `APPIMAGE_EXTRACT_AND_RUN=1` lets packaging helpers run without a FUSE mount. Tauri runs `npm run build` automatically. The normal Tauri release output is:

| Output | Location |
| --- | --- |
| Native executable | `target/release/edit-the-save-rpg-maker` |
| AppImage | `target/release/bundle/appimage/*.AppImage` |
| Debian package | `target/release/bundle/deb/*.deb` |

Use the native executable or AppImage on Arch. The native executable needs the compatible system GTK/WebKit libraries. For downloads, run `chmod +x` on the executable or AppImage first. AppImages normally use `fuse2`; use `--appimage-extract-and-run` when mounting is unavailable. The `.deb` is for compatible Debian-family systems. A build on a rolling distribution can require a newer glibc than other machines provide; the release workflow uses Ubuntu 24.04 for Linux builds.

For just the optimized executable, use `cargo tauri build --no-bundle`.

## Windows 10/11 x64

1. Install [Visual Studio 2022 Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022) with **Desktop development with C++**, the **MSVC v143 x64/x86** toolset, and a **Windows 10 or Windows 11 SDK**.
2. Install the [Microsoft Edge WebView2 Evergreen Runtime](https://developer.microsoft.com/microsoft-edge/webview2/) if missing. The portable EXE needs it. The NSIS installer downloads the bootstrapper if necessary.
3. Install [Node.js 24 LTS](https://nodejs.org/) with npm, [Git for Windows](https://git-scm.com/download/win), and [rustup](https://rustup.rs/). Use the MSVC Rust host, not MinGW.
4. Open a new **Developer PowerShell for VS 2022** in the project root:

```powershell
rustup default stable-x86_64-pc-windows-msvc
rustup update stable-x86_64-pc-windows-msvc
cargo install tauri-cli --version '=2.13.1' --locked
npm.cmd ci
cargo test --locked
cargo check --locked --features desktop
cargo tauri build
```

`src-tauri/tauri.windows.conf.json` replaces the Linux targets with `nsis`. Tauri fetches the installer tools automatically. The installer uses the current user's account.

- Portable: `target\release\edit-the-save-rpg-maker.exe` (use `cargo tauri build --no-bundle` for this alone).
- Installer: `target\release\bundle\nsis\*.exe`.

The portable build runs without installation. It still uses the system WebView2 runtime. Builds are unsigned; Windows SmartScreen may show a warning.

## Development and verification

`npm run tauri dev` launches the native app. The pinned npm CLI is also an alternative to installing the Cargo CLI: run `npm run tauri build` after `npm ci`. For TypeScript and Vite only, run `npm run build`. A plain `cargo build` does not run the frontend build or package the desktop app.

For a release smoke test, open a **copy** of a sample, edit gold, and cancel a file switch or window close. Save, reopen, choose **Restore from Backup**, and verify the original gold returns. Check that the pre-restore file is also listed. Use the desktop app: browser previews cannot list sibling files.

## GitHub Actions downloads

Every push to `main` builds both desktop apps. To start a build manually, open **Actions → Build Windows and Linux apps → Run workflow**, select `main`, and click **Run workflow**. Open the completed run and download a ZIP from **Artifacts**:

- `desktop-Windows-x64`: extract and run the portable `.exe` or the `-setup.exe` installer.
- `desktop-Linux-x64`: extract the AppImage, then run `chmod +x edit-the-save-rpg-maker-linux-x86_64.AppImage` and `./edit-the-save-rpg-maker-linux-x86_64.AppImage`. The ZIP also includes a native binary and a `.deb`.

## Tag-driven GitHub releases

`.github/workflows/release.yml` runs for every pushed tag. It tests and builds on Ubuntu 24.04 and Windows Server 2022, then publishes only if both jobs succeed. The publish job needs the repository's `GITHUB_TOKEN` to have `contents: write`; no personal token is needed.

Before tagging, update the version in `src-tauri/tauri.conf.json`, `src-tauri/Cargo.toml` and `package.json`, refresh both lockfiles, run the checks, and commit. The tag names the release; it does not rewrite package versions. Example for the current version:

```sh
git tag -a v0.1.0 -m "Edit the Save RPG Maker 0.1.0"
git push origin v0.1.0
```

The release contains the Linux binary, AppImage, `.deb`, portable Windows EXE, NSIS setup EXE, and `SHA256SUMS`. Re-running the workflow for an existing release replaces same-named assets.
