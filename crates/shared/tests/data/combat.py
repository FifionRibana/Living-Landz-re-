"""Fights of the reference (combat.py) that the Rust engine must give back, line by line.

python3 crates/shared/tests/data/combat.py <folder of combat.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import combat as C

random.seed(7)
ACTIONS, REACTIONS = [*C.ACT], [*C.REA]
ARMORS = [*C.ARMURE]


def person(side):
    posture = random.choice([*C.POSTURE])
    return {"stats": [random.randint(4, 18) for _ in range(6)], "level": random.randint(0, 18),
            "ranged": random.randint(0, 18), "weapon": random.choice([*C.ARME]), "armor": random.choice(ARMORS),
            "shield": random.random() < .3, "quality": random.choice([0, 20, 50, 63, 100]), "posture": posture,
            "habit": random.choice([None, None, *REACTIONS]), "side": side}


def build(one, rank):
    name = str(rank)
    if "foe" in one:
        return C.ennemi(one["foe"], name, one["side"], one["quality"])
    return C.personne(name, one["side"], one["stats"], one["level"], one["weapon"], one["armor"], one["shield"],
                      one["quality"], one["ranged"], one["posture"], one["habit"])


def line(e):
    who = lambda name: None if name is None else int(name)
    return [e["t"], e["cle"], who(e["a"]), who(e["d"]), *([e["action"], e["n"], e.get("r", 0), e["pv"]] if "pv" in e else [])]


def fight(seed):
    """Half of them are left to the habits, the others choose at random, even what they cannot do."""
    sides = random.choice([(1, 1), (1, 1), (1, 2), (2, 2), (3, 4), (1, 5)])
    foes = random.random() < .5
    setup = [person(0) for _ in range(sides[0])]
    setup += [{"foe": random.choice([*C.ENNEMI]), "side": 1, "quality": 50} if foes else person(1) for _ in range(sides[1])]
    continuous, gap, chosen = random.random() < .5, random.choice([0, 0, 1, 2]), random.random() < .5
    orders, reactions = [], []

    def decide(k, i):
        enemies = [j for j, c in enumerate(k["c"]) if c["camp"] != k["c"][i]["camp"]]
        order = C.par_defaut(k, i)
        if chosen and random.random() < .7:
            action = random.choices(ACTIONS, [6, 5, 5, 4, 3, 3, 1, .1])[0]
            order = (action, random.choice([None, *enemies]))
        orders.append([i, *order])
        return order

    def react(k, a, d, action, choices):
        reaction = C.reagir_par_defaut(k, a, d, action, choices)
        if chosen:
            reaction = random.choice([*REACTIONS, *choices, *choices, None])
        reactions.append([k["c"].index(d), choices, reaction])
        return reaction

    k = C.nouveau([build(one, i) for i, one in enumerate(setup)], seed, gap)
    (C.en_continu if continuous else C.jouer)(k, decide, react, 25)
    after = []
    for c in k["c"]:
        healer, spared = random.random() < .5, random.random() < .2
        after.append([healer, spared, *C.blessure(c, k["h"], healer, spared)])
    return {"seed": seed, "gap": gap, "continuous": continuous, "chosen": chosen, "fighters": setup, "orders": orders,
            "reactions": reactions, "log": [line(e) for e in k["journal"]], "after": after, "drawn": k["h"].i,
            "end": [[c["pv"], c["souffle"], c["reaction"], *c["usure"].values(), c["parti"], c["rendu"]] for c in k["c"]]}


with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "combat.json"), "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(fight(s), separators=(",", ":")) for s in range(1, 241)) + "\n]\n")
