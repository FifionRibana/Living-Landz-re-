"""Results of the reference (cultures.py) that the Rust rules must give back.

python3 crates/shared/tests/data/farming.py <folder of cultures.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import cultures as K

random.seed(5)
r6 = lambda v: float(f"{v:.12g}")
some = lambda a, b: r6(random.uniform(a, b))

growing = []
for slug, crop in K.CROP.items():
    for _ in range(12):
        given = [some(0, 1), some(-25, 38), some(0, 1)]
        growing.append({"crop": slug, "in": given, "out": K.pousse(crop, *given),
                        "stage": K.stade(given[0])})

soil = []
for _ in range(80):
    crop = random.choice([None, *K.CROP])
    given = [some(0, 100), some(0, 60), some(0, 3)]
    fertility, days, doses = given
    soil.append({"crop": crop, "in": given, "effect": K.effet_sol(fertility),
                 "restored": K.sol(fertility, K.CROP.get(crop), days),
                 "manured": K.sol(fertility, None, 0, doses),
                 "harvested": K.moissonne(fertility, K.CROP[crop or "wheat"])})

harvests = []
for slug, crop in K.CROP.items():
    for _ in range(4):
        given = [some(5, 100), some(0, 20), some(0, 1), some(0, 16)]
        distance = random.randint(0, 12)
        harvests.append({"crop": slug, "in": given, "distance": distance,
                         "kilos": K.recolte(crop, *given), "hours": K.heures(crop, given[1], distance),
                         "reach": K.couleur_distance(distance)})

pickings = []
for slug, orchard in K.ORCH.items():
    for month in range(1, 13):
        given = [some(0, 150), some(0, 20)]
        frozen = random.random() < .1
        pickings.append({"orchard": slug, "month": month, "in": given, "frozen": frozen,
                         "kilos": K.verger(orchard, month, *given, frozen)})

# Whole years, day after day, as in annee() of essai.py: the kilos of each harvest.
years = []
for rotation, mean, fertility, count in (
    (["wheat"], 10, 70, 5), (["wheat", "clover"], 10, 70, 5),
    (["wheat", "barley", "clover"], 10, 70, 5), (["wheat", "beans", None], 14, 70, 3),
    (["rye"], 2, 42, 2), (["maize", None], 12, 55, 3)):
    p, i, f, harvests_ = 0., 0, fertility, []
    for day in range(365 * count):
        t = K.temperature(day % 365, mean)
        crop = K.CROP[rotation[i % len(rotation)]] if rotation[i % len(rotation)] else None
        if crop is None:
            f, p = K.sol(f), p + (t > 5) / 7
            # Seven sevenths make a little less than one: essai.py rests an eighth day.
            if p >= 1 - 1e-9:
                p, i = 0, i + 1
            continue
        q, f = K.pousse(crop, p, t), K.sol(f, crop)
        p = 0. if q is None else q
        if p >= 1:
            harvests_.append([day, K.recolte(crop, f, 9)])
            p, i, f = 0, i + 1, K.moissonne(f, crop)
    years.append({"rotation": rotation, "mean": mean, "start": fertility, "days": 365 * count,
                  "harvests": harvests_, "fertility": f})

here = os.path.dirname(os.path.abspath(__file__))
with open(f"{here}/farming.json", "w") as f:
    json.dump({"growing": growing, "soil": soil, "harvests": harvests, "pickings": pickings,
               "years": years}, f, separators=(",", ":"))
