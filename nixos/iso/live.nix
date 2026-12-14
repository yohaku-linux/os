{ lib, modulesPath, pkgs, ... }:

{
  imports = [
    "${modulesPath}/installer/cd-dvd/installation-cd-base.nix"
  ];

  services.displayManager.ly.enable = lib.mkForce false;
  services.displayManager.autoLogin.enable = lib.mkForce false;

  # Ship the actual vector Japanese font used by kmscon.
  fonts = {
    fontconfig = {
      enable = true;
      defaultFonts.monospace = [ "Noto Sans Mono CJK JP" ];
    };
    packages = with pkgs; [
      noto-fonts-cjk-sans
    ];
  };

  services.kmscon = {
    enable = true;
    config = {
      font-engine = "pango";
      font-name = "Noto Sans Mono CJK JP";
      font-size = 20;
      grab-zoom-in = "<Ctrl>plus";
      grab-zoom-out = "<Ctrl>minus";
      palette = "base16-light";
      xkb-layout = "jp";
      xkb-model = "jp106";
    };
  };

  users.defaultUserShell = pkgs.bashInteractive;

  services.getty = {
    autologinUser = lib.mkForce "root";
    autologinOnce = false;
  };

  programs.bash.loginShellInit = ''
    if [[ "$EUID" -eq 0 && -z "''${YOHAKU_INSTALLER_AUTOSTARTED:-}" ]]; then
      export YOHAKU_INSTALLER_AUTOSTARTED=1
      export COLORTERM=truecolor
      yohaku-installer-preview
    fi
  '';

  isoImage.squashfsCompression = "zstd -Xcompression-level 3";
}
