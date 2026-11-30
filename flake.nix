{
  description = "dcli — declarative package management for Linux";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "x86_64-linux" "aarch64-linux" ];
      forAllSystems = f: nixpkgs.lib.genAttrs systems (system: f nixpkgs.legacyPackages.${system});
    in
    {
      packages = forAllSystems (pkgs: {
        default = pkgs.rustPlatform.buildRustPackage {
          pname = "dcli";
          version = (pkgs.lib.importTOML ./Cargo.toml).package.version;

          src = pkgs.lib.cleanSourceWith {
            src = ./.;
            filter = path: _type:
              !(builtins.elem (baseNameOf path) [ "target" "vendor" "result" ".git" ]);
          };

          cargoLock.lockFile = ./Cargo.lock;

          postInstall = ''
            install -Dm644 _dcli $out/share/zsh/site-functions/_dcli
          '';

          meta = with pkgs.lib; {
            description = "A declarative package management CLI tool for Linux";
            homepage = "https://gitlab.com/theblackdon/dcli";
            license = licenses.bsd0;
            mainProgram = "dcli";
            platforms = platforms.linux;
          };
        };
      });

      overlays.default = final: prev: {
        dcli = self.packages.${final.stdenv.hostPlatform.system}.default;
      };
    };
}
