# Layout of the macOS download, read by dmgbuild (see scripts/build-macos-dmg.sh).
# The arrow in the background image is drawn by examples/icons.rs.

format = "UDZO"
files = ["dist/sshedit.app"]
symlinks = {"Applications": "/Applications"}

background = "packaging/macos/dmg-background.png"  # dmgbuild also picks up the @2x file
# Tall enough to avoid scrolling when Finder shows its tab bar and path bar
window_rect = ((200, 200), (540, 400))
default_view = "icon-view"
icon_size = 112
text_size = 13
icon_locations = {"sshedit.app": (140, 160), "Applications": (400, 160)}
