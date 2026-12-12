{ lib, modulesPath, pkgs, ... }:

{
  imports = [
    "${modulesPath}/installer/cd-dvd/installation-cd-base.nix"
  ];

  # The Live ISO boots directly to the keyboard-driven installer.
  # Ly and the graphical session remain part of installed Yohaku systems,
  # but are not started before the installer on the Live ISO.
  services.displayManager.ly.enable = lib.mkForce false;
  services.displayManager.autoLogin.enable = lib.mkForce false;

  # KMSCON uses fontconfig/Pango and can render Japanese CJK glyphs.
  # The in-kernel virtual console's standard bitmap fonts do not provide
  # the full Japanese glyph set needed by the installer.
  fonts.fontconfig.enable = true;
  services.kmscon = {
    enable = true;
    config = {
      font-engine = "pango";
      font-name = "Noto Sans Mono CJK JP";
      font-size = 16;
      palette = "base16-light";
      xkb-layout = "jp";
      xkb-model = "jp106";
    };
  };

  # Ensure the automatic console login runs Bash and its loginShellInit hook.
  users.defaultUserShell = pkgs.bashInteractive;

  services.getty = {
    autologinUser = lib.mkForce "root";
    autologinOnce = false;
  };


  # KMSCON presents VT1 through a PTY (for example pts/0), so do not
  # compare tty(1) with /dev/tty1. The Live ISO autologs in root only.
  # Launch the installer for that root login, replacing the shell.
  programs.bash.loginShellInit = ''
    if [[ "$EUID" -eq 0 && -z "''${YOHAKU_INSTALLER_AUTOSTARTED:-}" ]]; then
      export YOHAKU_INSTALLER_AUTOSTARTED=1
      export COLORTERM=truecolor
      yohaku-installer-preview
    fi
  '';

  # Development Live image: lower compression keeps ISO builds quicker.
  isoImage.squashfsCompression = "zstd -Xcompression-level 3";
}
