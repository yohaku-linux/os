{ lib, pkgs, ... }:

let
  yohakuInstall = pkgs.writeShellApplication {
    name = "yohaku-install";
    runtimeInputs = with pkgs; [
      coreutils curl gum dosfstools e2fsprogs findutils gawk gnugrep jq
      networkmanager nixos-install-tools parted sudo systemd util-linux
    ];
    text = builtins.readFile ../../scripts/yohaku-install;
  };

  # Keep the existing terminal preview available for comparison.
  yohakuInstallerPreview = pkgs.rustPlatform.buildRustPackage {
    pname = "yohaku-installer-preview";
    version = "0.1.0";
    src = ../../installer-ui;
    cargoLock.lockFile = ../../installer-ui/Cargo.lock;
    meta.mainProgram = "yohaku-installer-preview";
  };

  pythonWithGtk = pkgs.python3.withPackages (pythonPackages: [
    pythonPackages.pygobject3
  ]);

  gtkTypelibPath = lib.makeSearchPath "lib/girepository-1.0" [
    pkgs.gtk4
    pkgs.glib
    pkgs.pango
    pkgs.gdk-pixbuf
    pkgs.cairo
    pkgs.graphene
  ];

  gtkLibraryPath = lib.makeLibraryPath [
    pkgs.gtk4
    pkgs.glib
    pkgs.pango
    pkgs.gdk-pixbuf
    pkgs.cairo
    pkgs.cairo-gobject
    pkgs.graphene
    pkgs.harfbuzz
  ];

  yohakuInstallerGui = pkgs.writeShellApplication {
    name = "yohaku-installer-gui";
    runtimeInputs = [
      pythonWithGtk
      pkgs.gtk4
      pkgs.gobject-introspection
      pkgs.systemd
      pkgs.util-linux
    ];
    text = ''
      export GI_TYPELIB_PATH="${gtkTypelibPath}"
      export LD_LIBRARY_PATH="${gtkLibraryPath}''${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}"
      export GDK_BACKEND=wayland
      exec ${pythonWithGtk}/bin/python3 ${../../installer-gui/main.py}
    '';
  };

  installerDesktop = pkgs.makeDesktopItem {
    name = "yohaku-installer";
    desktopName = "Install Yohaku Linux";
    genericName = "System Installer";
    comment = "Install Yohaku Linux to a disk";
    exec = "yohaku-installer-gui";
    icon = "system-software-install";
    terminal = false;
    categories = [ "System" "Settings" ];
  };
in
{
  environment.systemPackages = [
    pkgs.systemd
    pkgs.util-linux
    yohakuInstall
    yohakuInstallerPreview
    yohakuInstallerGui
    installerDesktop
  ];

  services.cage = {
    enable = true;
    user = "root";
    program = "${yohakuInstallerGui}/bin/yohaku-installer-gui";
    environment = {
      XKB_DEFAULT_LAYOUT = "jp";
      XKB_DEFAULT_MODEL = "jp106";
    };
  };

  environment.etc."yohaku/modules".source = ../modules;
}
