{ pkgs, ... }:

let
  yohakuUpdate = pkgs.writeShellApplication {
    name = "yohaku-update";
    runtimeInputs = with pkgs; [
      coreutils
      jq
      nix
      nixos-rebuild-ng
      sudo
    ];
    text = builtins.readFile ../../scripts/yohaku-update;
  };

  updaterDesktop = pkgs.makeDesktopItem {
    name = "yohaku-update";
    desktopName = "Yohaku Linuxを更新";
    genericName = "Yohaku Linux updater";
    comment = "Yohaku Linuxの更新を確認して適用します";
    exec = "foot -e yohaku-update";
    icon = "system-software-update";
    terminal = false;
    categories = [ "System" "Settings" ];
  };
in
{
  environment.systemPackages = [
    yohakuUpdate
    updaterDesktop
  ];
}
