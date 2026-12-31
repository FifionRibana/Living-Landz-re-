"""Results of the reference (qualite.py) that the Rust rules must give back.

python3 crates/shared/tests/data/goods.py <folder of qualite.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import essai
import qualite

random.seed(11)
r6 = lambda v: float(f"{v:.12g}")

# One store, filled and emptied in turn.
piles, steps = [], []
for _ in range(150):
    if random.random() < .6:
        new = (random.randint(1, 30), r6(random.uniform(20, 90)), r6(random.uniform(20, 100)))
        qualite.ranger(piles, new)
        step = {"does": "store", "in": new}
    else:
        asked = (random.randint(1, 60), random.choice([0, 0, 50, 70]))
        step = {"does": "take", "in": asked, "got": qualite.prendre(piles, *asked)}
    steps.append(step | {"after": [[r6(v) for v in pile] for pile in piles]})

making = []
for _ in range(80):
    given = [r6(random.uniform(0, 20)), random.randint(0, 9)]
    given += [r6(random.uniform(0, 100)) for _ in range(3)]
    pace, chance = random.choice(list(qualite.RYTHME)), r6(random.random())
    causes = dict(qualite.causes(*given, pace))
    making.append({"in": given + [chance], "pace": pace, "causes": causes,
                   "quality": qualite.qualite(*given, pace, chance)})

using = []
for _ in range(80):
    quality, condition, amount = [r6(random.uniform(0, 100)) for _ in range(3)]
    kind, material = random.choice(list(qualite.J["wear"])), random.choice(list(qualite.J["material_wear"]))
    using.append({"quality": quality, "condition": condition, "amount": amount,
                  "class": kind, "material": material,
                  "value": qualite.valeur(quality, condition),
                  "effect": qualite.effet(quality, condition),
                  "left": qualite.use(kind, condition, quality, amount, material)})

repairing = []
for _ in range(60):
    condition, best = sorted(r6(random.uniform(0, 100)) for _ in range(2))
    given = [condition, best, r6(random.uniform(0, 18)), random.randint(0, 9)]
    repairing.append({"in": given, "out": qualite.reparer(*given)})

buildings = []
for _ in range(80):
    condition, days = r6(random.uniform(0, 100)), r6(random.uniform(0, 200))
    wall, roof = [random.choice(list(qualite.B[key])) for key in ("wall_per_day", "roof_per_day")]
    lived_in, winter, storms = random.random() < .5, random.random() < .5, random.randint(0, 3)
    buildings.append({"condition": condition, "wall": wall, "roof": roof, "days": days,
                      "lived_in": lived_in, "winter": winter, "storms": storms,
                      "left": qualite.batiment_use(condition, wall, roof, days, lived_in, winter, storms),
                      "level": qualite.batiment_etat(condition)["slug"],
                      "lost": qualite.ruine(days)})
keeping = []
for _ in range(80):
    freshness, per_day, days = r6(random.uniform(0, 100)), r6(random.uniform(0, .4)), r6(random.uniform(0, 9))
    place = random.choice(list(qualite.J["storage"]))
    group = random.choice([None, "grain", "legume", "fruit", "viande", "poisson", "laitage"])
    temperature, leak = r6(random.uniform(-15, 30)), random.choice([1, 1.15, 1.5, 2])
    left = qualite.fraicheur(freshness, per_day, days, place, group, temperature, leak)
    keeping.append({"freshness": freshness, "per_day": per_day, "days": days, "place": place,
                    "group": group, "temperature": temperature, "leak": leak,
                    "left": left, "feeds": qualite.nourrit(left)})

winters = [essai.temperature(day) < 5 for day in range(365)]

with open(os.path.join(os.path.dirname(__file__), "goods.json"), "w") as out:
    json.dump({"piles": steps, "making": making, "using": using, "repairing": repairing,
               "buildings": buildings, "winters": winters, "keeping": keeping}, out, separators=(",", ":"))
    out.write("\n")
