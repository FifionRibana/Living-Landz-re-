"""What the reference (territoire.py) says of the ranks and of the state of a parcel.

python3 crates/shared/tests/data/ranks.py <folder of territoire.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import territoire as T

random.seed(7)
asked = [n for rank in T.J["ranks"] for n in rank.get("needs", [])] + T.J["workshops"]
ranks = []
for _ in range(150):
    rank, people = random.choice(T.RANG), random.choice([0, 199, 200, 1500, 4999, 5000, 20000, 30000])
    built = random.sample(asked, random.choice([0, 3, 8, 14, len(asked)]))
    missing = T.conditions(rank, people, built)
    ranks.append({"rank": rank, "people": people, "built": built, "missing": missing})
states = []
for _ in range(25):
    weeks, condition, seen = [random.random() < 0.4 for _ in range(12)], 100, []
    for paid in weeks:
        condition = T.etat(condition, paid)
        seen.append(condition)
    states.append({"paid": weeks, "condition": seen, "contestable": [T.contestable(one) for one in seen]})
here = os.path.dirname(os.path.abspath(__file__))
with open(f"{here}/ranks.json", "w") as out:
    json.dump({"ranks": ranks, "hours": [T.entretien(n) for n in range(8)], "states": states}, out,
              separators=(",", ":"))
