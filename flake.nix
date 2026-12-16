{
  description = "Yohaku Linux - NixOS configuration";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

    # Niri Spatial is versioned independently from Nixpkgs and Yohaku.
    niri-spatial = {
      url = "github:niri-spatial/depth-workspaces";
      inputs.nixpkgs.follows = "nixpkgs";
    };
  };

  outputs = { self, nixpkgs, niri-spatial, ... }:
    let
      system = "x86_64-linux";

      baseModules = [
        ./nixos/modules/base.nix
        ./nixos/modules/japanese.nix
      ];

      sharedModules = baseModules ++ [
        ./nixos/modules/desktop/niri.nix
        ./nixos/modules/desktop/packages.nix
      ];
    in
    {
      # Reusable NixOS module for installed systems and other configurations.
      # The consumer can share its own nixpkgs and niri-spatial lock inputs.
      nixosModules.default = { lib, pkgs, ... }: {
        imports = sharedModules;
        programs.niri.package = lib.mkDefault niri-spatial.packages.${pkgs.system}.niri;
      };

      # Installed systems may opt into the updater; the Live ISO does not
      # include this module, so it will not show an unusable update launcher.
      nixosModules.updater = {
        imports = [ ./nixos/modules/update.nix ];
      };

      nixosConfigurations.yohaku-live = nixpkgs.lib.nixosSystem {
        inherit system;

        # The Live ISO is an installer environment, not the installed
        # Niri desktop. Keep its boot/session stack independent.
        modules = baseModules ++ [
          ./nixos/iso/live.nix
          ./nixos/iso/installer.nix
        ];
      };

      packages.${system}.iso =
        self.nixosConfigurations.yohaku-live.config.system.build.isoImage;
    };
}
