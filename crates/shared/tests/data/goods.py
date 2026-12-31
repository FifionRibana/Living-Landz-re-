"""Results of the reference (qualite.py) that the Rust rules must give back.

python3 crates/shared/tests/data/goods.py <folder of qualite.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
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

with open(os.path.join(os.path.dirname(__file__), "goods.json"), "w") as out:
    json.dump({"piles": steps, "making": making, "using": using}, out, separators=(",", ":"))
    out.write("\n")
