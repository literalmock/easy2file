# dmgbuild settings for the Easy2File Converter installer window.
# Run via scripts/release.sh, which passes -D app=<path to .app>.
import os

app = defines["app"]  # noqa: F821  (provided by dmgbuild)
app_name = os.path.basename(app)

files = [app]
symlinks = {"Applications": "/Applications"}
icon = os.path.join(app, "Contents", "Resources", "icon.icns")  # the disk's own icon

format = "UDZO"
compression_level = 9

window_rect = ((200, 120), (660, 400))
default_view = "icon-view"
icon_size = 128
text_size = 13
show_status_bar = False
show_tab_view = False
show_toolbar = False
show_pathbar = False
show_sidebar = False

icon_locations = {
    app_name: (170, 180),
    "Applications": (490, 180),
    # Hidden files go far outside the window, so they stay out of sight even for
    # people who show hidden files in Finder.
    ".VolumeIcon.icns": (2000, 2000),
    ".background": (2000, 2000),
    ".fseventsd": (2000, 2000),
    ".Trashes": (2000, 2000),
    ".DS_Store": (2000, 2000),
}
