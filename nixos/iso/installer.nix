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

  yohakuInstallerGui = pkgs.stdenvNoCC.mkDerivation {
    pname = "yohaku-installer-gui";
    version = "0.1.0";
    src = ../../installer-gui;

    nativeBuildInputs = with pkgs; [
      gobject-introspection
      makeWrapper
      wrapGAppsHook4
    ];
    buildInputs = [
      pythonWithGtk
      pkgs.gtk4
    ];

    dontBuild = true;

    installPhase = ''
      mkdir -p "$out/bin" "$out/share/yohaku-installer"
      install -Dm644 "$src/main.py" "$out/share/yohaku-installer/main.py"
      makeWrapper "${pythonWithGtk}/bin/python3" "$out/bin/yohaku-installer-gui" \
        --add-flags "$out/share/yohaku-installer/main.py" \
        --prefix PATH : "${lib.makeBinPath [ pkgs.systemd pkgs.util-linux ]}" \
        --set GDK_BACKEND wayland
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
    user = "nixos";
    program = "${yohakuInstallerGui}/bin/yohaku-installer-gui";

    # Keep the installer recoverable and observable when the display fails.
    extraArguments = [
      "-D" # Send Cage/wlroots diagnostics to the system journal.
      "-s" # Permit Ctrl+Alt+Fn virtual-terminal switching.
    ];

    environment = {
      XKB_DEFAULT_LAYOUT = "jp";
      XKB_DEFAULT_MODEL = "jp106";

      # Do not fail when a VM or unusual device exposes no input devices.
      WLR_LIBINPUT_NO_DEVICES = "1";

      # Prefer predictable software rendering in the lightweight installer.
      WLR_RENDERER = "pixman";
      WLR_NO_HARDWARE_CURSORS = "1";
      GSK_RENDERER = "cairo";
    };
  };

  environment.etc."yohaku/modules".source = ../modules;
}
