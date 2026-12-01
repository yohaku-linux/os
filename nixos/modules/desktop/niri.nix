{ ... }:

{
  # Use the Yohaku Linux Niri configuration instead of Niri's built-in
  # default keybindings. The compositor package itself remains unchanged.
  programs.niri.enable = true;
  services.displayManager.ly.enable = true;
  programs.xwayland.enable = true;

  xdg.portal.enable = true;

  environment.etc."niri/config.kdl".source = ../../config/niri.kdl;

  # Niri is launched by its systemd user service, so set NIRI_CONFIG there
  # to make the OS-provided configuration apply to the graphical session.
  systemd.user.services.niri.environment.NIRI_CONFIG = "/etc/niri/config.kdl";
}
