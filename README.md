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

## Build from source

Requires Rust and Xcode Command Line Tools (`xcrun actool` for the macOS app icon):

```sh
cargo run -p labelapp
```

To bundle a local `.app` and `.dmg`:

```sh
cargo build --release -p labelapp
scripts/package-macos.sh bundle --version 0.1.0 --binary target/release/labelapp
scripts/package-macos.sh dmg --version 0.1.0 --app dist/LabelApp.app
```

See [PACKAGING.md](PACKAGING.md) for release signing, notarization, and Homebrew tap automation details.

## License

GPL-3.0-or-later
