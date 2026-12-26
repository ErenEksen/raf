{
  description = "Raf, a fast desktop-integrated Linux file manager";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-26.11";

  outputs =
    { self, nixpkgs }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      manifest = (pkgs.lib.importTOML ./Cargo.toml).package;
    in
    {
      packages.${system} = {
        raf = pkgs.rustPlatform.buildRustPackage {
          pname = manifest.name;
          version = manifest.version;
          src = pkgs.lib.cleanSource ./.;
          cargoLock.lockFile = ./Cargo.lock;

          nativeBuildInputs = [
            pkgs.pkg-config
            pkgs.wrapGAppsHook4
          ];
          buildInputs = [ pkgs.gtk4 ];

          postInstall = ''
            install -Dm644 data/dev.erencan.Raf.desktop $out/share/applications/dev.erencan.Raf.desktop
            install -Dm644 data/dev.erencan.Raf.service.in $out/share/dbus-1/services/dev.erencan.Raf.service
            install -Dm644 data/org.freedesktop.FileManager1.service.in $out/share/dbus-1/services/org.freedesktop.FileManager1.service
            install -Dm644 data/raf.service.in $out/lib/systemd/user/raf.service
            install -Dm644 data/dev.erencan.Raf.svg $out/share/icons/hicolor/scalable/apps/dev.erencan.Raf.svg
            substituteInPlace \
              $out/share/dbus-1/services/dev.erencan.Raf.service \
              $out/share/dbus-1/services/org.freedesktop.FileManager1.service \
              $out/lib/systemd/user/raf.service \
              --replace-fail @bindir@ $out/bin
          '';

          meta = {
            description = "Fast desktop-integrated Linux file manager";
            homepage = "https://github.com/erencanucarr/raf";
            license = pkgs.lib.licenses.gpl3Plus;
            mainProgram = "raf";
            platforms = [ system ];
          };
        };
        default = self.packages.${system}.raf;
      };

      devShells.${system}.default = pkgs.mkShell {
        nativeBuildInputs = [
          pkgs.cargo
          pkgs.rustc
          pkgs.clippy
          pkgs.rustfmt
          pkgs.rust-analyzer
          pkgs.pkg-config
        ];
        buildInputs = [ pkgs.gtk4 ];
        RUST_SRC_PATH = "${pkgs.rustPlatform.rustLibSrc}";
      };

      checks.${system} = {
        build = self.packages.${system}.raf;
        clippy = self.packages.${system}.raf.overrideAttrs (old: {
          pname = "raf-clippy";
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
          buildPhase = ''
            runHook preBuild
            cargo clippy --all-targets --offline -- -D warnings
            runHook postBuild
          '';
          doCheck = false;
          installPhase = "touch $out";
          postInstall = "";
          dontFixup = true;
        });
        format =
          pkgs.runCommand "raf-format"
            {
              nativeBuildInputs = [
                pkgs.rustfmt
                pkgs.nixfmt
              ];
            }
            ''
              rustfmt --check --edition 2024 ${./src}/main.rs
              nixfmt --check ${./flake.nix} ${./nix}/*.nix
              touch $out
            '';
      };

      homeManagerModules.default = import ./nix/hm-module.nix self;

      formatter.${system} = pkgs.nixfmt;
    };
}
