#!/usr/bin/env nu

# Cross-platform build, package, and release runner for LabelApp.
# Works locally, on a homelab machine, and inside GitHub Actions via `nix develop -c nu scripts/release.nu ...`.

const DEFAULT_REPO = "flaticols/labelapp"
const APP_IDENTITY = "Developer ID Application"

def main [] {
  help main
}

# Run workspace unit tests and clippy with locked dependencies.
def "main check" [] {
  print "Running cargo test --workspace --locked..."
  ^cargo test --workspace --locked
  print "Running cargo clippy --workspace --all-targets --locked..."
  ^cargo clippy --workspace --all-targets --locked
}

# Build and package LabelApp for the current OS (universal macOS bundle + DMG + app.zip + latest.json, or Linux tarball).
def "main package" [
  --version: string        # Override release version (e.g. 0.3.0)
  --tag: string            # Git tag (e.g. v0.3.0)
  --out-dir: string = "dist"
  --native                 # Build only the host architecture on macOS (faster local builds)
  --repo: string           # GitHub repository (owner/name)
] {
  let meta = resolve-meta $version $tag $out_dir $repo
  mkdir $meta.out_dir

  match $nu.os-info.name {
    "macos" => { package-macos $meta $native }
    "linux" => { package-linux $meta }
    _ => { error make { msg: $"Unsupported OS: ($nu.os-info.name)" } }
  }
}

# Publish packaged artifacts in --out-dir to GitHub Releases and update Homebrew tap when configured.
def "main publish" [
  --tag: string            # Release tag (e.g. v0.3.0)
  --version: string        # Release version (defaults to tag without leading 'v')
  --out-dir: string = "dist"
  --repo: string           # GitHub repository (owner/name)
] {
  let meta = resolve-meta $version $tag $out_dir $repo
  if not $meta.is_release {
    error make { msg: "Provide --tag (e.g. v0.3.0) or --version when publishing." }
  }
  publish-github-release $meta
  if $nu.os-info.name == "macos" and not ($meta.tag | str contains "-") {
    update-homebrew-tap $meta
  }
}

# Build, package, and optionally publish a release in one step.
def "main release" [
  --version: string
  --tag: string
  --out-dir: string = "dist"
  --native
  --publish
  --repo: string
] {
  let meta = resolve-meta $version $tag $out_dir $repo
  mkdir $meta.out_dir

  match $nu.os-info.name {
    "macos" => { package-macos $meta $native }
    "linux" => { package-linux $meta }
    _ => { error make { msg: $"Unsupported OS: ($nu.os-info.name)" } }
  }

  if $publish {
    if not $meta.is_release {
      error make { msg: "Cannot publish without a release --tag or --version." }
    }
    publish-github-release $meta
    if $nu.os-info.name == "macos" and not ($meta.tag | str contains "-") {
      update-homebrew-tap $meta
    }
  }
}

def resolve-meta [version_arg?: string, tag_arg?: string, out_dir: string = "dist", repo_arg?: string] {
  let gh_ref = ($env.GITHUB_REF? | default "")
  let gh_ref_name = ($env.GITHUB_REF_NAME? | default "")
  let gh_sha = ($env.GITHUB_SHA? | default "local")
  let repo = if ($repo_arg | is-not-empty) {
    $repo_arg
  } else {
    $env.GITHUB_REPOSITORY? | default $DEFAULT_REPO
  }

  let resolved = if ($tag_arg | is-not-empty) {
    let clean_tag = if ($tag_arg | str starts-with "v") { $tag_arg } else { $"v($tag_arg)" }
    {
      version: ($clean_tag | str trim --left --char "v")
      tag: $clean_tag
      is_release: true
    }
  } else if ($version_arg | is-not-empty) {
    let ver = ($version_arg | str trim --left --char "v")
    {
      version: $ver
      tag: $"v($ver)"
      is_release: true
    }
  } else if ($gh_ref | str starts-with "refs/tags/") {
    let ver = ($gh_ref_name | str trim --left --char "v")
    {
      version: $ver
      tag: $gh_ref_name
      is_release: true
    }
  } else if (($env.GITHUB_EVENT_NAME? | default "") == "workflow_dispatch") {
    let short_sha = ($gh_sha | str substring 0..<7)
    {
      version: $"0.0.0-($short_sha)"
      tag: ""
      is_release: false
    }
  } else {
    let cargo_ver = (open Cargo.toml | get workspace.package.version)
    {
      version: $cargo_ver
      tag: $"v($cargo_ver)"
      is_release: false
    }
  }

  {
    version: $resolved.version
    tag: $resolved.tag
    is_release: $resolved.is_release
    out_dir: $out_dir
    repo: $repo
  }
}

def write-sha256 [file_path: string] {
  let digest = (open --raw $file_path | hash sha256)
  let name = ($file_path | path basename)
  let sha_path = $"($file_path).sha256"
  $"($digest)  ($name)\n" | save --force $sha_path
  { digest: $digest, path: $sha_path }
}

def package-macos [meta: record, native: bool] {
  $env.MACOSX_DEPLOYMENT_TARGET = "13.0"

  let app_dir = ($meta.out_dir | path join "LabelApp.app")
  let dmg_path = ($meta.out_dir | path join $"LabelApp-($meta.version).dmg")
  let app_zip_path = ($meta.out_dir | path join $"LabelApp-($meta.version).app.zip")

  let cert_b64 = ($env.MACOS_APP_CERT_P12_BASE64? | default "")
  let cert_pw = ($env.MACOS_APP_CERT_P12_PASSWORD? | default "")
  let keychain_pw = ($env.KEYCHAIN_PASSWORD? | default "")
  let notary_key_id = ($env.NOTARY_KEY_ID? | default "")
  let notary_issuer_id = ($env.NOTARY_ISSUER_ID? | default "")
  let notary_p8_b64 = ($env.NOTARY_KEY_P8_BASE64? | default "")

  let do_sign = ($cert_b64 | is-not-empty)
  let do_notarize = $do_sign and ($notary_p8_b64 | is-not-empty)
  let identity = if $do_sign { $APP_IDENTITY } else { "-" }

  if $native {
    let host_triple = (^rustc -vV | lines | where ($it | str starts-with "host:") | first | split row " " | last)
    print $"Building macOS native release binary for ($host_triple)..."
    ^cargo build --release --locked -p labelapp --target $host_triple
    ^scripts/package-macos.sh bundle --version $meta.version --binary $"target/($host_triple)/release/labelapp" --sign-identity $identity --out-dir $meta.out_dir
  } else {
    print "Building universal macOS release binary (arm64 + x86_64)..."
    ^cargo build --release --locked -p labelapp --target aarch64-apple-darwin
    ^cargo build --release --locked -p labelapp --target x86_64-apple-darwin

    if $do_sign {
      import-signing-cert $cert_b64 $cert_pw $keychain_pw
    } else {
      print "Signing secrets absent - producing ad-hoc-signed bundle."
    }

    ^scripts/package-macos.sh bundle --version $meta.version --arm64-binary "target/aarch64-apple-darwin/release/labelapp" --x86_64-binary "target/x86_64-apple-darwin/release/labelapp" --sign-identity $identity --out-dir $meta.out_dir
  }

  if $native and $do_sign {
    import-signing-cert $cert_b64 $cert_pw $keychain_pw
    ^codesign --force --deep --options runtime --timestamp --sign $identity $app_dir
    ^codesign --verify --deep --strict --verbose=2 $app_dir
  }

  if $do_notarize {
    notarize-app $app_dir $notary_p8_b64 $notary_key_id $notary_issuer_id
  }

  ^scripts/package-macos.sh dmg --version $meta.version --app $app_dir --sign-identity $identity --out-dir $meta.out_dir

  if $do_notarize {
    notarize-dmg $dmg_path $notary_p8_b64 $notary_key_id $notary_issuer_id
  }

  rm --force $app_zip_path
  ^ditto -c -k --keepParent $app_dir $app_zip_path

  let dmg_sha = (write-sha256 $dmg_path)
  let zip_sha = (write-sha256 $app_zip_path)

  if $meta.is_release and not ($meta.tag | str contains "-") {
    let zip_name = ($app_zip_path | path basename)
    let latest_path = ($meta.out_dir | path join "latest.json")
    {
      version: $meta.version
      tag: $meta.tag
      download_url: $"https://github.com/($meta.repo)/releases/download/($meta.tag)/($zip_name)"
      sha256: $zip_sha.digest
      notes: $"LabelApp ($meta.tag) \(universal macOS build, signed & notarized\)."
      html_url: $"https://github.com/($meta.repo)/releases/tag/($meta.tag)"
    } | to json --indent 2 | save --force $latest_path
    print $"Wrote ($latest_path)"
  }

  print $"Packaged ($dmg_path) \(sha256: ($dmg_sha.digest)\)"
  print $"Packaged ($app_zip_path) \(sha256: ($zip_sha.digest)\)"
}

def package-linux [meta: record] {
  let arch = $nu.os-info.arch
  let stage = ($meta.out_dir | path join $"labelapp-($meta.version)-linux-($arch)")
  let tarball = ($meta.out_dir | path join $"LabelApp-($meta.version)-linux-($arch).tar.gz")

  print $"Building Linux release binary \(($arch)\)..."
  ^cargo build --release --locked -p labelapp

  rm --recursive --force $stage
  mkdir $stage
  cp target/release/labelapp ($stage | path join "labelapp")
  cp README.md ($stage | path join "README.md")

  rm --force $tarball
  ^tar -C $meta.out_dir -czf $tarball ($stage | path basename)
  rm --recursive --force $stage

  let sha = (write-sha256 $tarball)
  print $"Packaged ($tarball) \(sha256: ($sha.digest)\)"
}

def import-signing-cert [cert_b64: string, cert_pw: string, keychain_pw: string] {
  let tmp = ($env.RUNNER_TEMP? | default (mktemp -d))
  let keychain = ($tmp | path join "build.keychain-db")
  let p12 = ($tmp | path join "app.p12")

  $cert_b64 | str replace --all --regex '\s+' '' | decode base64 | save --force $p12
  try { ^security delete-keychain $keychain } catch { }
  ^security create-keychain -p $keychain_pw $keychain
  ^security set-keychain-settings -lut 21600 $keychain
  ^security unlock-keychain -p $keychain_pw $keychain
  ^security default-keychain -s $keychain
  ^security import $p12 -k $keychain -P $cert_pw -A
  ^security set-key-partition-list -S "apple-tool:,apple:" -s -k $keychain_pw $keychain
  ^security list-keychains -d user -s $keychain "login.keychain-db"
  rm --force $p12
  ^security find-identity -v -p codesigning $keychain
}

def notarize-app [app_dir: string, notary_p8_b64: string, key_id: string, issuer_id: string] {
  let tmp = ($env.RUNNER_TEMP? | default (mktemp -d))
  let p8 = ($tmp | path join "notary.p8")
  let zip_tmp = ($tmp | path join "LabelApp-notary.zip")

  $notary_p8_b64 | str replace --all --regex '\s+' '' | decode base64 | save --force $p8
  try {
    ^ditto -c -k --keepParent $app_dir $zip_tmp
    ^xcrun notarytool submit $zip_tmp --key $p8 --key-id $key_id --issuer $issuer_id --wait
    ^xcrun stapler staple $app_dir
    ^xcrun stapler validate $app_dir
  } catch { |err|
    rm --force $zip_tmp $p8
    error make { msg: $"App notarization failed: ($err.msg)" }
  }
  rm --force $zip_tmp $p8
}

def notarize-dmg [dmg_path: string, notary_p8_b64: string, key_id: string, issuer_id: string] {
  let tmp = ($env.RUNNER_TEMP? | default (mktemp -d))
  let p8 = ($tmp | path join "notary.p8")

  $notary_p8_b64 | str replace --all --regex '\s+' '' | decode base64 | save --force $p8
  try {
    ^xcrun notarytool submit $dmg_path --key $p8 --key-id $key_id --issuer $issuer_id --wait
    ^xcrun stapler staple $dmg_path
    ^xcrun stapler validate $dmg_path
    ^spctl -a -t open --context context:primary-signature -v $dmg_path
  } catch { |err|
    rm --force $p8
    error make { msg: $"DMG notarization failed: ($err.msg)" }
  }
  rm --force $p8
}

def publish-github-release [meta: record] {
  let candidates = [
    ($meta.out_dir | path join $"LabelApp-($meta.version).dmg")
    ($meta.out_dir | path join $"LabelApp-($meta.version).dmg.sha256")
    ($meta.out_dir | path join $"LabelApp-($meta.version).app.zip")
    ($meta.out_dir | path join $"LabelApp-($meta.version).app.zip.sha256")
    ($meta.out_dir | path join $"LabelApp-($meta.version)-linux-($nu.os-info.arch).tar.gz")
    ($meta.out_dir | path join $"LabelApp-($meta.version)-linux-($nu.os-info.arch).tar.gz.sha256")
    ($meta.out_dir | path join "latest.json")
  ]
  let assets = ($candidates | where ($it | path exists))
  if ($assets | is-empty) {
    error make { msg: $"No release assets found in ($meta.out_dir) for ($meta.version)" }
  }

  let notes = $"LabelApp ($meta.tag) \(universal macOS build, signed & notarized\)."
  let prerelease_flag = if ($meta.tag | str contains "-") { ["--prerelease"] } else { [] }

  ^gh release create $meta.tag ...$assets --repo $meta.repo --title $meta.tag --notes $notes --draft ...$prerelease_flag
  ^gh release edit $meta.tag --repo $meta.repo --draft=false
}

def update-homebrew-tap [meta: record] {
  let token = ($env.HOMEBREW_TAP_TOKEN? | default ($env.GORELEASER_GITHUB_TOKEN? | default ""))
  if ($token | is-empty) {
    print "HOMEBREW_TAP_TOKEN (or GORELEASER_GITHUB_TOKEN) is absent - skipping flaticols/homebrew-apps cask update."
    return
  }

  let sha_file = ($meta.out_dir | path join $"LabelApp-($meta.version).dmg.sha256")
  let sha256 = (open --raw $sha_file | split words | first)

  let tmp = ($env.RUNNER_TEMP? | default (mktemp -d))
  let tap_dir = ($tmp | path join "homebrew-apps")
  rm --recursive --force $tap_dir
  ^git clone $"https://x-access-token:($token)@github.com/flaticols/homebrew-apps.git" $tap_dir

  let cask_path = ($tap_dir | path join "Casks" "labelapp.rb")
  mkdir ($tap_dir | path join "Casks")

  let cask = [
    'cask "labelapp" do'
    $"  version \"($meta.version)\""
    $"  sha256 \"($sha256)\""
    ''
    $"  url \"https://github.com/($meta.repo)/releases/download/v#{version}/LabelApp-#{version}.dmg\""
    '  name "LabelApp"'
    '  desc "Label designer and USB print utility for Brother P-Touch printers"'
    $"  homepage \"https://github.com/($meta.repo)\""
    ''
    '  depends_on macos: :ventura'
    ''
    '  app "LabelApp.app"'
    '  binary "#{appdir}/LabelApp.app/Contents/MacOS/labelapp"'
    ''
    '  zap trash: ['
    '    "~/Library/Application Support/dev.labelapp.labelapp",'
    '    "~/Library/Preferences/dev.flaticols.labelapp.plist",'
    '    "~/Library/Saved Application State/dev.flaticols.labelapp.savedState",'
    '  ]'
    'end'
    ''
  ] | str join "\n"

  $cask | save --force $cask_path

  do {
    cd $tap_dir
    ^git config user.name "Denis Panfilov"
    ^git config user.email "gh@flaticols.dev"
    ^git add Casks/labelapp.rb
    let diff = (^git diff --cached --quiet | complete)
    if $diff.exit_code == 0 {
      print "Casks/labelapp.rb is already up to date."
      return
    }
    ^git commit -m $"Brew cask update for labelapp version v($meta.version)"
    ^git push origin main
  }
}
