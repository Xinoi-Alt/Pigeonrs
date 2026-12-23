{
  description = "Rust development environment";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";
    flake-utils.url = "github:numtide/flake-utils";
  };

  outputs = { self, nixpkgs, flake-utils }:
    flake-utils.lib.eachDefaultSystem (system:
      let
        pkgs = import nixpkgs {
          inherit system;
        };
        isLinux = pkgs.stdenv.hostPlatform.isLinux;

        # Werden erst zur Laufzeit per dlopen geladen
        guiLibs = pkgs.lib.optionals isLinux (with pkgs; [
          # iced (winit/wgpu)
          wayland
          libxkbcommon
          vulkan-loader
          libGL
          # rfd (Dateidialog über das XDG-Portal)
          dbus
        ]);
      in {
        devShells.default = pkgs.mkShell {
          packages = with pkgs; [
            rustc
            cargo
            rustfmt
            clippy
            rust-analyzer

            pkg-config
            openssl

            lldb
          ] ++ guiLibs
            # Ersatzdialog von rfd, falls kein Portal erreichbar ist
            ++ pkgs.lib.optionals isLinux [ pkgs.zenity ];

          shellHook = ''
            export LD_LIBRARY_PATH="${pkgs.lib.makeLibraryPath guiLibs}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"

            echo "Rust development environment"
            rustc --version
            cargo --version
          '';

          RUST_BACKTRACE = "1";
        };
      });
}
