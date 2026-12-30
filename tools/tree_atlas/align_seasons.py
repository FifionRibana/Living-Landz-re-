"""Give each tree the same place in the atlas for the four seasons.

The meshes of the game then stay as they are when the season changes: only the two layers
of the season are replaced. Reads the output of docs/arbres/reference/atlas.py.

Usage: python3 tools/tree_atlas/align_seasons.py docs/arbres/atlas assets/sprites/trees/atlas
"""

import json
import math
import shutil
import sys
from pathlib import Path

import cv2
import numpy as np

SEASONS = ("spring", "summer", "autumn", "winter")
LAYERS = 2


def frame(cells):
    """The smallest picture that holds those of the four seasons, foot on foot."""
    left = max(c["pied"] for c in cells)
    right = max(math.ceil(left - c["pied"]) + c["l"] for c in cells)
    return {"l": right, "h": max(c["h"] for c in cells), "pied": left, "ppm": cells[0]["ppm"]}


def place(frames, size, margin):
    """Shelves, the highest pictures first, each on the shelf where it wastes the least.

    All is aligned on 8 pixels, for the smaller levels of the texture.
    """
    shelves, tops = [], [0] * LAYERS
    for key in sorted(frames, key=lambda key: (-frames[key]["h"], -frames[key]["l"], key)):
        f = frames[key]
        width, height = ((f[side] + 2 * margin + 7) // 8 * 8 for side in "lh")
        shelf = min(
            (s for s in shelves if s["h"] >= height and s["x"] + width <= size),
            key=lambda s: (s["h"], s["x"]),
            default=None,
        )
        if shelf is None:
            layer = next((i for i in range(LAYERS) if tops[i] + height <= size), None)
            if layer is None:
                sys.exit(f"The pictures do not fit in {LAYERS} layers.")
            shelf = {"c": layer, "x": 0, "y": tops[layer], "h": height}
            tops[layer] += height
            shelves.append(shelf)
        f.update(c=shelf["c"], x=shelf["x"] + margin, y=shelf["y"] + margin)
        shelf["x"] += width


def main(source, target):
    atlas = json.loads((source / "atlas.json").read_text())
    size, series = atlas["cote"], atlas["series"]
    frames = {
        key: frame([series[season]["images"][key] for season in SEASONS])
        for key in series["summer"]["images"]
    }
    place(frames, size, atlas["marge"])

    target.mkdir(parents=True, exist_ok=True)
    for i in range(series["always"]["couches"]):
        shutil.copyfile(source / f"always_{i}.png", target / f"always_{i}.png")
    for season in SEASONS:
        old = [
            cv2.imread(str(source / f"{season}_{i}.png"), cv2.IMREAD_UNCHANGED)
            for i in range(series[season]["couches"])
        ]
        new = np.zeros((LAYERS, size, size, 4), np.uint8)
        for key, f in frames.items():
            c = series[season]["images"][key]
            x, y = f["x"] + round(f["pied"] - c["pied"]), f["y"] + f["h"] - c["h"]
            picture = old[c["c"]][c["y"] : c["y"] + c["h"], c["x"] : c["x"] + c["l"]]
            new[f["c"], y : y + c["h"], x : x + c["l"]] = picture
        # What cannot be seen weighs nothing in the file.
        new[new[..., 3] == 0] = 0
        for i in range(LAYERS):
            cv2.imwrite(str(target / f"{season}_{i}.png"), new[i], [cv2.IMWRITE_PNG_COMPRESSION, 9])

    atlas["series"] = {
        "always": series["always"],
        "seasons": {"couches": LAYERS, "images": frames},
    }
    (target / "atlas.json").write_text(json.dumps(atlas, separators=(",", ":")))
    print(f"{len(frames)} trees at the same place in {len(SEASONS)} seasons")


if __name__ == "__main__":
    main(Path(sys.argv[1]), Path(sys.argv[2]))
