# LabelApp

Desktop label designer and USB print utility for Brother P-Touch label printers, built with Rust and GPUI.

<img width="1611" height="1014" alt="image" src="https://github.com/user-attachments/assets/9aa6998c-2fa0-4a79-b487-5e473ac46cf8" />


## Install via Homebrew

```sh
brew install --cask flaticols/apps/labelapp
```

Or tap first:

```sh
brew tap flaticols/apps
brew install --cask labelapp
```

## Build with Nix (macOS & Linux)

Run directly or install with flakes:

```sh
nix run github:flaticols/labelapp
nix profile install github:flaticols/labelapp
```

From a local checkout:

```sh
nix build            # build result/bin/labelapp
nix run              # launch LabelApp
nix run .#check      # run workspace tests and clippy
nix run .#package    # build and package release artifacts into dist/
nix develop          # enter dev shell (also exposes labelapp-check / labelapp-package / labelapp-release)
```

## Build from source

Requires Rust (pinned in `rust-toolchain.toml`) and Xcode Command Line Tools on macOS (`xcrun actool` for the macOS app icon):

```sh
cargo run -p labelapp
```

To bundle a local macOS `.app` and `.dmg` (or Linux `.tar.gz` via `release.nu`):

```sh
nu scripts/release.nu package --native
```

Or using `package-macos.sh` directly:

```sh
cargo build --release -p labelapp
scripts/package-macos.sh bundle --version 0.3.0 --binary target/release/labelapp
scripts/package-macos.sh dmg --version 0.3.0 --app dist/LabelApp.app
```

See [PACKAGING.md](PACKAGING.md) for release signing, notarization, and Homebrew tap automation details.

## Settings and agent CLI

Open **LabelApp → Settings…** (`⌘,`) to change the interface font and size without changing printed labels. The **Agent CLI** page has copyable starter commands for Claude Code, Codex, pi, Antigravity, and Zed. The Zed command puts the prompt on your clipboard for the Agent Panel; the other commands pass it to the agent directly.

The Homebrew cask links the `labelapp` CLI. For a manual install, use `/Applications/LabelApp.app/Contents/MacOS/labelapp`. From source, run `cargo run -p labelapp -- --help`, or use the path to your built binary (such as `./target/debug/labelapp`).

```sh
labelapp --help
labelapp templates
labelapp render --text 'Rack A / Switch 1' --tape-width 12 --output rack-a.png
labelapp print --text 'Rack A / Switch 1' --tape-width 12
```

`render` and `print` also accept `--template FILE` instead of `--text`. `templates` lists saved templates and their TOML paths as JSON. `render` needs no printer and won’t overwrite an existing PNG. `print` uses physical tape and requires a Brother P-Touch USB printer with a matching cassette.

## License

GPL-3.0-or-later
