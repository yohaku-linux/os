{ pkgs, ... }:

let
  yohakuInstall = pkgs.writeShellApplication {
    name = "yohaku-install";
    runtimeInputs = with pkgs; [
      coreutils curl gum dosfstools e2fsprogs findutils gawk gnugrep jq
      networkmanager nixos-install-tools parted sudo systemd util-linux
    ];
    text = builtins.readFile ../../scripts/yohaku-install;
  };

  yohakuInstallerPreview = pkgs.rustPlatform.buildRustPackage {
    pname = "yohaku-installer-preview";
    version = "0.1.0";
    src = ../../installer-ui;
    cargoLock.lockFile = ../../installer-ui/Cargo.lock;
    meta.mainProgram = "yohaku-installer-preview";
  };

  installerDesktop = pkgs.makeDesktopItem {
    name = "yohaku-installer";
    desktopName = "Install Yohaku Linux";
    genericName = "System Installer";
    comment = "Install Yohaku Linux to a disk";
    exec = "foot -e yohaku-install";
    icon = "system-software-install";
    terminal = false;
    categories = [ "System" "Settings" ];
  };
in
{
  environment.systemPackages = [
    pkgs.systemd
    pkgs.curl
    pkgs.networkmanager
    yohakuInstall
    yohakuInstallerPreview
    installerDesktop
  ];

  environment.etc."yohaku/modules".source = ../modules;
}
