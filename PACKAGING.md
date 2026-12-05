# Packaging & Signed macOS Releases

LabelApp builds a universal (`arm64` + `x86_64`) `LabelApp.app` (`CFBundleIdentifier`: `dev.flaticols.labelapp`) packaged inside `LabelApp-<version>.dmg` via `.github/workflows/release.yml`.

## Local bundle & DMG test

```sh
cargo build --release -p labelapp
scripts/package-macos.sh bundle --version 0.1.0 --binary target/release/labelapp
scripts/package-macos.sh dmg --version 0.1.0 --app dist/LabelApp.app
```

## GitHub Actions secrets for signed & notarized releases

Add these under **Settings -> Secrets and variables -> Actions** on `flaticols/labelapp`:

| Secret | Value |
|---|---|
| `MACOS_APP_CERT_P12_BASE64` | Base64 of your `Developer ID Application` `.p12` |
| `MACOS_APP_CERT_P12_PASSWORD` | Password set when exporting the `.p12` |
| `KEYCHAIN_PASSWORD` | Any random password for the temporary CI keychain |
| `NOTARY_KEY_ID` | App Store Connect API Key ID |
| `NOTARY_ISSUER_ID` | App Store Connect API Issuer ID |
| `NOTARY_KEY_P8_BASE64` | Base64 of `AuthKey_*.p8` |
| `HOMEBREW_TAP_TOKEN` | GitHub PAT with `Contents: Read and write` on `flaticols/homebrew-apps` (to auto-update `Casks/labelapp.rb` on stable releases) |

When these secrets are absent, `.github/workflows/release.yml` still builds an ad-hoc-signed `.dmg` artifact so you can test packaging before configuring secrets.

## Cutting a release

```sh
git tag v0.1.0
git push origin v0.1.0
```

## Homebrew tap

Your Homebrew tap is `flaticols/homebrew-apps` (`brew tap flaticols/apps`). Stable tag releases (`vX.Y.Z` without a `-prerelease` suffix) automatically update `Casks/labelapp.rb` in `flaticols/homebrew-apps` when `HOMEBREW_TAP_TOKEN` (or `GORELEASER_GITHUB_TOKEN`) is set.
