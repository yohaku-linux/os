{ lib, modulesPath, ... }:

{
  imports = [
    "${modulesPath}/installer/cd-dvd/installation-cd-base.nix"
  ];

  # The Live ISO boots directly to the keyboard-driven installer.
  # Ly and the graphical session remain part of installed Yohaku systems,
  # but are not started before the installer on the Live ISO.
  services.displayManager.ly.enable = lib.mkForce false;
  services.displayManager.autoLogin.enable = lib.mkForce false;

  services.getty = {
    autologinUser = lib.mkForce "root";
    autologinOnce = true;
  };

  # The Live ISO's first root login is performed automatically on tty1.
  # Start the installer from that login shell instead of showing a prompt.
  programs.bash.loginShellInit = ''
    if [[ "''${TTY:-}" == "tty1" && -z "''${YOHAKU_INSTALLER_AUTOSTARTED:-}" ]]; then
      export YOHAKU_INSTALLER_AUTOSTARTED=1
      exec yohaku-install
    fi
  '';

  # Development Live image: lower compression keeps ISO builds quicker.
  isoImage.squashfsCompression = "zstd -Xcompression-level 3";
}
