{
  description = "LabelApp - repeatable dev, package, and release flake for macOS and Linux";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    rust-overlay = {
      url = "github:oxalica/rust-overlay";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, rust-overlay }:
    let
      systems = [
        "aarch64-darwin"
        "x86_64-darwin"
        "x86_64-linux"
        "aarch64-linux"
      ];
      forAllSystems = f:
        nixpkgs.lib.genAttrs systems (system:
          f (import nixpkgs {
            inherit system;
            overlays = [ rust-overlay.overlays.default ];
          }));
      cargoMeta = builtins.fromTOML (builtins.readFile ./Cargo.toml);
      mkTooling = pkgs:
        let
          isDarwin = pkgs.stdenv.hostPlatform.isDarwin;
          isLinux = pkgs.stdenv.hostPlatform.isLinux;
          rustToolchain = pkgs.rust-bin.fromRustupToolchainFile ./rust-toolchain.toml;
          rustPlatform = pkgs.makeRustPlatform {
            cargo = rustToolchain;
            rustc = rustToolchain;
          };
          commonPackages = [
            rustToolchain
            pkgs.nushell
            pkgs.pkg-config
            pkgs.gh
            pkgs.git
          ];
          darwinPackages = pkgs.lib.optionals isDarwin [
            pkgs.libiconv
          ];
          linuxPackages = pkgs.lib.optionals isLinux [
            pkgs.clang
            pkgs.fontconfig
            pkgs.freetype
            pkgs.libusb1
            pkgs.libxkbcommon
            pkgs.mold
            pkgs.openssl
            pkgs.vulkan-loader
            pkgs.wayland
            pkgs.xorg.libX11
            pkgs.xorg.libXcursor
            pkgs.xorg.libXi
            pkgs.xorg.libxcb
          ];
          allPackages = commonPackages ++ darwinPackages ++ linuxPackages;
          linuxLibPath = pkgs.lib.makeLibraryPath linuxPackages;
          mkRunner = binName: subcmd:
            pkgs.writeShellApplication {
              name = binName;
              runtimeInputs = allPackages;
              text = ''
                ${pkgs.lib.optionalString isDarwin ''export MACOSX_DEPLOYMENT_TARGET="13.0"''}
                ${pkgs.lib.optionalString isLinux ''export LD_LIBRARY_PATH="${linuxLibPath}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"''}
                exec nu "${./scripts/release.nu}" ${subcmd} "$@"
              '';
            };
        in
        {
          inherit
            isDarwin
            isLinux
            rustPlatform
            darwinPackages
            linuxPackages
            allPackages
            linuxLibPath
            mkRunner
            ;
        };
    in
    {
      packages = forAllSystems (pkgs:
        let
          t = mkTooling pkgs;
          labelapp = t.rustPlatform.buildRustPackage {
            pname = "labelapp";
            version = cargoMeta.workspace.package.version;

            src = pkgs.lib.fileset.toSource {
              root = ./.;
              fileset = pkgs.lib.fileset.unions [
                ./Cargo.toml
                ./Cargo.lock
                ./crates
              ];
            };

            cargoLock = {
              lockFile = ./Cargo.lock;
              outputHashes = {
                "ptouch-core-0.15.9" = "sha256-5E5/73OYP4fV2WGYcCCtPqmNTRA7p200KosxYfpNVVI=";
                "ptouch-render-0.15.9" = "sha256-5E5/73OYP4fV2WGYcCCtPqmNTRA7p200KosxYfpNVVI=";
              };
            };

            cargoBuildFlags = [ "-p" "labelapp" ];
            cargoTestFlags = [ "--workspace" ];

            nativeBuildInputs = [ pkgs.pkg-config ]
              ++ pkgs.lib.optionals t.isLinux [ pkgs.clang pkgs.makeWrapper ];

            buildInputs = t.darwinPackages ++ t.linuxPackages;

            MACOSX_DEPLOYMENT_TARGET =
              pkgs.lib.optionalString t.isDarwin "13.0";

            postInstall = pkgs.lib.optionalString t.isLinux ''
              wrapProgram "$out/bin/labelapp" \
                --prefix LD_LIBRARY_PATH : "${t.linuxLibPath}"
            '';

            meta = with pkgs.lib; {
              description = "Desktop label designer and USB print utility for Brother P-Touch label printers";
              homepage = "https://github.com/flaticols/labelapp";
              license = licenses.gpl3Plus;
              mainProgram = "labelapp";
              platforms = platforms.darwin ++ platforms.linux;
            };
          };
        in
        {
          inherit labelapp;
          default = labelapp;
        });

      apps = forAllSystems (pkgs:
        let
          t = mkTooling pkgs;
          mkApp = name: subcmd:
            let
              drv = t.mkRunner "labelapp-${name}" subcmd;
            in
            {
              type = "app";
              program = "${drv}/bin/labelapp-${name}";
            };
        in
        {
          check = mkApp "check" "check";
          package = mkApp "package" "package";
          publish = mkApp "publish" "publish";
          release = mkApp "release" "release";
        });

      devShells = forAllSystems (pkgs:
        let
          t = mkTooling pkgs;
          wrappers = [
            (t.mkRunner "labelapp-check" "check")
            (t.mkRunner "labelapp-package" "package")
            (t.mkRunner "labelapp-publish" "publish")
            (t.mkRunner "labelapp-release" "release")
          ];
        in
        {
          default = pkgs.mkShell {
            packages = t.allPackages ++ wrappers;

            MACOSX_DEPLOYMENT_TARGET =
              pkgs.lib.optionalString t.isDarwin "13.0";

            LD_LIBRARY_PATH =
              pkgs.lib.optionalString t.isLinux t.linuxLibPath;

            shellHook = ''
              export PATH="$PWD/target/release:$PATH"
            '';
          };
        });
    };
}
