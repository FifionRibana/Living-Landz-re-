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

with open(os.path.join(os.path.dirname(__file__), "goods.json"), "w") as out:
    json.dump({"piles": steps}, out, separators=(",", ":"))
    out.write("\n")
