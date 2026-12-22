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
    nativeBuildInputs = [ pkgs.pkg-config ];
    buildInputs = [ pkgs.gtk3 ];
    # Build a small CLDR lookup table without adding Python to the live system.
    YOHAKU_CITIES = pkgs.runCommand "yohaku-cities-ja.tsv" {
      nativeBuildInputs = [ (pkgs.python3.withPackages (ps: [ ps.babel ])) ];
    } ''
      python - > "$out" <<'PYTHON'
      from babel import Locale
      from babel.core import get_global
      cities = {z: data["city"] for z, data in Locale.parse("ja").time_zones.items() if "city" in data}
      for old, new in get_global("zone_aliases").items():
          if old in cities:
              cities.setdefault(new, cities[old])
          # Keep historical aliases searchable by ID without renaming other cities.
      for zone, city in sorted(cities.items()):
          print(zone, city, sep="\t")
      PYTHON
    '';
    cargoLock.lockFile = ../../installer-ui/Cargo.lock;
    meta.mainProgram = "yohaku-installer-preview";
  };

  gui = pkgs.writeShellScript "yohaku-gui" ''
    export PATH="/run/current-system/sw/bin:$PATH"
    export XKB_DEFAULT_LAYOUT=jp
    export GTK_THEME=Adwaita
    exec ${yohakuInstallerPreview}/bin/yohaku-installer-preview --gui
  '';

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
  services.cage = {
    enable = true;
    user = "nixos";
    program = gui;
    extraArguments = [ "-s" ];
    environment = {
      WLR_RENDERER = "pixman";
      XKB_DEFAULT_LAYOUT = "jp";
    };
  };

  # Keep tty1 for Cage until it exits. Other VTs still run the console preview.
  systemd.targets.getty.wants = pkgs.lib.mkForce [ ];
  systemd.services.cage-tty1.unitConfig = {
    OnFailure = "kmsconvt@tty1.service";
    OnSuccess = "kmsconvt@tty1.service";
  };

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
