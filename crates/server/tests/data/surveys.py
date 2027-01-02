"""Walks of the reference (territoire.py) that the server must find again.

python3 crates/server/tests/data/surveys.py <folder of territoire.py>
"""
import json
import os
import sys

sys.path.insert(0, sys.argv[1])
import territoire as T

LEVEL, HELPERS = 6, 3
SOILS = ["plain", "forest", "rock", "river", "sea", "field"]


def soil(a):
    q, r = T.axial(a)
    return SOILS[(q * 7 + r * 3) % 6]


def others(a):
    q, r = T.axial(a)
    return (q * 5 + r) % 11 == 0


surveys = []
for x, y in [(0, 0), (3, -2), (-5, 4), (900, -700), (-61, -17), (12, 30)]:
    home = T.double(*T.graine(x, y))
    for parcel, side in sorted(T.cotes([home]).items()):
        for shared in (False, True):
            walk = T.borner(parcel, [home], soil, others if shared else lambda a: False, LEVEL, HELPERS)
            posts = [(t, a) for t, a, what in walk if what == "post"]
            surveys.append({
                "home": T.axial(home), "parcel": T.axial(parcel), "side": T.axial(side), "shared": shared,
                "posts": [T.axial(a) for _, a in posts], "at": [round(t, 6) for t, _ in posts],
            })
out = {"world_seed": T.PA["world_seed"], "level": LEVEL, "helpers": HELPERS, "surveys": surveys}
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "surveys.json"), "w") as file:
    json.dump(out, file, separators=(",", ":"))
print(len(surveys), "surveys")
