{ lib, ... }:

{
  networking.hostName = lib.mkDefault "yohaku";
  networking.networkmanager.enable = true;

  # Include redistributable firmware for common Wi-Fi and device hardware.
  hardware.enableRedistributableFirmware = true;

  time.timeZone = "Asia/Tokyo";

  programs.nix-ld.enable = true;

  nixpkgs.config.allowUnfree = true;

  nix.settings.experimental-features = [
    "nix-command"
    "flakes"
  ];
}
