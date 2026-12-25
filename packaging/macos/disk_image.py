"""Build and inspect Finder's drag-to-install view without launching Finder."""

from pathlib import Path
import subprocess
import sys
import tempfile

import dmgbuild
from ds_store import DSStore


def package(app, image):
    locations = {
        app.name: (155, 195),
        "Applications": (465, 195),
    }
    settings = {
        "format": "UDZO",
        "files": [str(app)],
        "symlinks": {"Applications": "/Applications"},
        "background": str(Path(__file__).with_name("ogb-dmg.png")),
        "window_rect": ((100, 100), (620, 454)),
        "icon_size": 96,
        "icon_locations": locations,
        "show_toolbar": False,
        "show_status_bar": False,
        "show_sidebar": False,
    }
    dmgbuild.build_dmg(image, "OscGoesBrrr", settings=settings)

    with tempfile.TemporaryDirectory() as directory:
        mount = Path(directory) / "volume"
        subprocess.run(
            ["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", mount, image],
            check=True,
        )
        try:
            subprocess.run(
                ["codesign", "--verify", "--deep", "--strict", mount / app.name],
                check=True,
            )
            assert (mount / "Applications").readlink() == Path("/Applications")
            assert (mount / ".background.tiff").is_file()
            with DSStore.open(str(mount / ".DS_Store"), "r") as store:
                icons = store["."]["icvp"]
                assert icons["backgroundType"] == 2 and icons["backgroundImageAlias"]
                assert icons["iconSize"] == settings["icon_size"]
                for name, expected in locations.items():
                    assert tuple(store[name]["Iloc"]) == expected
        finally:
            subprocess.run(["hdiutil", "detach", mount], check=True)


if __name__ == "__main__":
    package(Path(sys.argv[1]), sys.argv[2])
