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

# Decisions of a herd. The reference counts in columns and half rows; the neighbours come in the
# order of GridCell::neighbors. Where it contradicts regles.md, the game follows the latter, so
# these cases are left out: wolves bold by day, bears and elephants in front of people, winters
# told by the cold rather than by the month.
AXIAL = ((1, 0), (0, 1), (-1, 1), (-1, 0), (0, -1), (1, -1))
B.VOIS = [(q, 2 * r + q) for q, r in AXIAL]
half = lambda cell: (cell[0], 2 * cell[1] + cell[0])
axial = lambda cell: [cell[0], (cell[1] - cell[0]) // 2]
GROUNDS = ["forest", "meadow", "field_green", "field_ripe", "orchard", "pasture", "coop", "hives",
           "village", "water", "bare"]
WEIGHTS = [6, 5, 2, 2, 1, 2, 1, 1, 1, 1, 1]
near = lambda reach: [random.randint(-reach, reach), random.randint(-reach, reach)]


def drawing(draws):
    def draw():
        draws.append(some(0, 1))
        return draws[-1]
    return draw


decisions = []
while len(decisions) < 600:
    slug = random.choice(list(B.ESP))
    species = B.ESP[slug]
    hour, month, moon = random.randrange(24), random.randint(1, 12), random.random() < .2
    winter = month in B.R["winter"]["den_months"]
    hunger, cell = some(0, 1), near(3)
    around = [cell, *([cell[0] + q, cell[1] + r] for q, r in AXIAL)]
    ground = random.choices(GROUNDS, WEIGHTS, k=7)
    people = [[near(7), random.randint(1, 4), random.random() < .2] for _ in range(random.choice([0, 0, 0, 1, 2]))]
    others = [[random.choice(["wolf", "redDeer", "hare", "boar", "antelope"]), near(8)]
              for _ in range(random.randint(0, 3))]
    bold = B.hardi(slug, hunger * (1.35 if winter else 1), moon)
    if slug == "wolf" and bold and 6 <= hour < 20 or species["temper"] == "bold" and people:
        continue
    den, trace = near(4), [random.choice(around) for _ in range(random.randint(0, 12))]
    avoids = [c for c in around if random.random() < .2]
    herd = {"e": slug, "case": half(cell), "gite": half(den), "faim": hunger, "but": None,
            "trace": [half(c) for c in trace], "evite": {half(c): 1 for c in avoids}}
    soil = {half(c): g for c, g in zip(around, ground)}
    draws = []
    to, mood = B.decider(herd, soil.get, hour, month, drawing(draws), [(half(c), n, t) for c, n, t in people],
                         [{"e": e, "case": half(c)} for e, c in others], moon, -1 if winter else 10)
    decisions.append({"species": slug, "cell": cell, "den": den, "hunger": hunger, "trace": trace, "avoids": avoids,
                      "ground": ground, "people": people, "others": others, "hour": hour, "month": month,
                      "moon": moon, "draws": draws, "to": axial(to), "mood": mood})

gatherings = []
for slug, species in B.ESP.items():
    for count in (1, species["group"][0], random.randint(1, 90)):
        forest, open_ = ([near(12) for _ in range(random.choice([0, 5, 30]))] for _ in range(2))
        if not forest and not open_:
            continue
        draws = []
        herds = B.troupeaux({slug: count}, {"forest": forest, "open": open_}, drawing(draws))
        gatherings.append({"species": slug, "count": count, "forest": forest, "open": open_, "draws": draws,
                           "herds": [[h["n"], h["case"], h["faim"]] for h in herds]})

# The place of each animal around its herd, and who sees it.
places = []
for beast in B.J["wild"] + B.J["farm"]:
    for count in (1, random.randint(2, 12), 70):
        draws, heading = [], some(-3, 3)
        out = B.placer({"e": beast["slug"], "n": count}, drawing(draws), heading)
        places.append({"species": beast["slug"], "count": count, "heading": heading, "draws": draws, "out": out})

sights = [{"count": n, "sight": sight, "perception": eye, "distance": far,
           "out": B.visible({"n": n}, sight, eye, far)}
          for n in (1, 10, 11) for sight in (4, 7) for eye in (3, 10, 11, 14, 15, 20) for far in range(1, 13)]

# What they do to people. In the game, wolves are only bold at night: see `meet`.
TARGETS = ["open_flock", "fence", "dog", "shepherd", "shepherd_and_dog", "shed", "hives"]
attacks = []
for slug in ("wolf", "fox", "bear", "boar"):
    for target in TARGETS:
        for _ in range(4):
            draws = []
            out = B.attaque(slug, target, drawing(draws))
            attacks.append({"species": slug, "target": target, "draws": draws, "out": out})
damages = [{"species": e, "count": n, "ground": g, "out": B.degats(e, n, g)}
           for e in B.ESP for n in (1, 7, 8, 60) for g in ("field_green", "field_ripe", "orchard", "orchard_young", "meadow")]
meetings = [{"species": e, "hunger": h, "people": n, "torch": t, "night": d, "out": B.rencontre(e, h, n, t, d)}
            for e in B.ESP for h in (.5, .95) for n in (1, 2, 3) for t in (False, True) for d in (False, True)]

with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "wildlife.json"), "w") as out:
    json.dump({"capacities": capacities, "zones": zones, "decisions": decisions,
               "gatherings": gatherings, "places": places, "sights": sights,
               "attacks": attacks, "damages": damages, "meetings": meetings}, out, separators=(",", ":"))
