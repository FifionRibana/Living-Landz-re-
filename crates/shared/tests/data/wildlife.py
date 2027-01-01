"""Results of the reference (betes.py) that the Rust rules must give back.

python3 crates/shared/tests/data/wildlife.py <folder of betes.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import betes as B

random.seed(5)
some = lambda a, b: float(f"{random.uniform(a, b):.12g}")
BIOMES = sorted({b for e in B.ESP.values() for b in e["biomes"]} | {"Ocean", "Ice"})

capacities = []
for slug, species in B.ESP.items():
    for _ in range(12):
        biomes = {random.choice([*species["biomes"], *BIOMES]): some(0, .6) for _ in range(3)}
        mean, cover = some(species["temp_min_c"] - 5, species["temp_max_c"] + 5), some(0, 1)
        capacities.append({"species": slug, "biomes": biomes, "mean": mean, "cover": cover,
                           "out": B.capacite(slug, biomes, mean, cover)})

# Zones of every kind, day after day: some empty, some without prey, some cold.
zones = []
for _ in range(40):
    biomes = {random.choice(BIOMES): some(.2, .6) for _ in range(2)}
    mean = some(-15, 30)
    room = {e: B.capacite(e, biomes, mean) for e in B.ESP}
    count = {e: random.choice([0, some(0, 40), k]) for e, k in room.items()}
    around = {e: some(0, 40) for e in B.ESP}
    zone = {"biomes": biomes, "mean": mean, "count": count, "around": around}
    for _ in range(random.choice([1, 3, 90])):
        zone["days"] = zone.get("days", 0) + 1
        count = B.un_jour(count, room, {}, around)
    zones.append(zone | {"out": count})

with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "wildlife.json"), "w") as out:
    json.dump({"capacities": capacities, "zones": zones}, out, separators=(",", ":"))
