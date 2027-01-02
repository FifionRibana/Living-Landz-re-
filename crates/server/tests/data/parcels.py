"""Parcels of the reference (territoire.py) that the server must find again.

python3 crates/server/tests/data/parcels.py <folder of territoire.py>
"""
import json
import os
import sys

sys.path.insert(0, sys.argv[1])
import territoire as T

FROM, SIDE = [[-30, -30], [30000, -12000], [-7000, 9000]], 60

names, cells = [], []
for q0, r0 in FROM:
    for q in range(q0, q0 + SIDE):
        for r in range(r0, r0 + SIDE):
            seed = T.parcelle(T.double(q, r))
            if seed not in names:
                names.append(seed)
            cells.append(names.index(seed))
parcels = [[*T.axial(seed), len(T.cases_de(seed))] for seed in names]
out = {"world_seed": T.PA["world_seed"], "from": FROM, "side": SIDE, "parcels": parcels, "cells": cells}
with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "parcels.json"), "w") as file:
    json.dump(out, file, separators=(",", ":"))
print(len(parcels), "parcels")
