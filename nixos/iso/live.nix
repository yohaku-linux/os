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
      xkb-layout = "jp";
      xkb-model = "jp106";
    };
  };

  # Ensure the automatic console login runs Bash and its loginShellInit hook.
  users.defaultUserShell = pkgs.bashInteractive;

  services.getty = {
    autologinUser = lib.mkForce "root";
    autologinOnce = true;
  };

  # KMSCON's one-time autologin helper calls touch before login.
  # Its systemd service needs coreutils explicitly on PATH.
  systemd.services."kmsconvt@".environment.PATH =
    lib.makeBinPath [ pkgs.coreutils ];

  # KMSCON starts a login shell on tty1. Start the installer from that shell.
  programs.bash.loginShellInit = ''
    if [[ "$(tty 2>/dev/null || true)" == "/dev/tty1" && -z "''${YOHAKU_INSTALLER_AUTOSTARTED:-}" ]]; then
      export YOHAKU_INSTALLER_AUTOSTARTED=1
      exec yohaku-install
    fi
  '';

  # Development Live image: lower compression keeps ISO builds quicker.
  isoImage.squashfsCompression = "zstd -Xcompression-level 3";
}
