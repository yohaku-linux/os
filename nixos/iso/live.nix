{ lib, modulesPath, pkgs, ... }:

{
  imports = [
    "${modulesPath}/installer/cd-dvd/installation-cd-base.nix"
  ];

  services.displayManager.ly.enable = lib.mkForce false;
  services.displayManager.autoLogin.enable = lib.mkForce false;

  # Cage starts the GTK installer directly on tty1. KMSCON is not used
  # because it owns the display/VT that Cage needs for Wayland.
  services.kmscon.enable = lib.mkForce false;

  fonts = {
    fontconfig = {
      enable = true;
      defaultFonts = {
        sansSerif = [ "Noto Sans CJK JP" ];
        monospace = [ "Noto Sans Mono CJK JP" ];
      };
    };
    packages = with pkgs; [
      noto-fonts-cjk-sans
    ];
  };

  isoImage.squashfsCompression = "zstd -Xcompression-level 3";
}
