"""Answers of the reference (territoire.py) that the Rust rule must give back, cell by cell.

python3 crates/shared/tests/data/territory.py <folder of territoire.py>
"""
import json
import os
import sys

sys.path.insert(0, sys.argv[1])
import essai
import territoire as T
from vallee import BATI, CASES, CHAMPS, O, mis, rues_en, terrain, voisines

# The game has no deposits: a mine, a quarry and an extraction site only ask for a street.
for building in T.BAT.values():
    if building.get("on") != "shore":
        building.pop("on", None)

LETTER = {None: ".", "Water": "W", "OtherDomain": "D", "Outside": "O", "Occupied": "B",
          "Rank": "R", "Ground": "G", "NoStreet": "N", "TooDeep": "F"}
SOIL = {"sea": 1, "river": 16, "plain": 5, "forest": 17, "rock": 12}
WANTED = [*T.BAT, "field", "street"]


def world(name, **changes):
    m = essai.monde(**changes)
    known = sorted({b for a in CASES for b in [a, *voisines(a)]})
    cells = [[*T.axial(a), SOIL[terrain(a)], m["domaine"](a) or 0, m["bati"].get(a),
              int(a in m["champs"]), int(a in m["rues"])] for a in known]
    answers = {}
    for wanted in WANTED:
        quay = T.BAT.get(wanted, {}).get("on") == "shore"
        # A quay may stand in the water here: the reference refuses it there.
        answers[wanted] = "".join(
            "?" if quay and terrain(a) in ("sea", "river") else LETTER[(T.refus(a, wanted, m) or (None,))[0]]
            for a in CASES)
    return {"name": name, "rank": m["rang"], "cells": cells, "asked": [T.axial(a) for a in CASES],
            "answers": answers, "isolated": [T.axial(a) for a in T.isoles(m)]}


base = essai.monde()
beside = {**base["tout"], **{a: 2 for a in T.cases_de(base["voisin"])}}
# Rows of houses and of fields that go away from the streets, further than they may.
rows = {**BATI, **{mis((4, h)): "huttePalierI" for h in (4, 6, 8, 10)}}
worlds = [
    world("valley"),
    world("neighbour", tout=beside, rang="village", bati=rows),
    world("one street left", rues=set(list(rues_en())[:6]) | {O}, rang="city"),
    world("no street", rues=set(), rang="town"),
    world("nothing yet", rues=set(), bati={}, champs={}),
]
market = [{"cells": n, "lost": T.eloignement((0, 0), (0, 2 * n))[0], "way": T.eloignement((0, 0), (0, 2 * n))[1]}
          for n in range(0, 15)]
phrases = {"OtherDomain": T.phrase(("OtherDomain", "Valmont")), "Rank": T.phrase(("Rank", "village")),
           "Ground": T.phrase(("Ground", T.J["ground_fr"]["shore"])), "TooDeep": T.phrase(("TooDeep", None))}
here = os.path.dirname(os.path.abspath(__file__))
with open(f"{here}/territory.json", "w") as out:
    json.dump({"worlds": worlds, "market": market, "phrases": phrases}, out, ensure_ascii=False, separators=(",", ":"))
