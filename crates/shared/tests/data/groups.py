"""Battles of the reference (groupes.py) that the Rust engine must give back, line by line.

python3 crates/shared/tests/data/groups.py <folder of groupes.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import combat as C
import groupes as Q

random.seed(11)
KINDS, ORDERS, COVERS = [*Q.TYPE], [*Q.ORDRE], [*Q.ABRI]
REACTIONS = [*C.REA]


def axial(cell):
    return [cell[0], (cell[1] - cell[0]) // 2]


def cell(x, r):
    return (x, 2 * r + x)


def group(side, at):
    officer = random.random() < .85
    return {"side": side, "kind": random.choice(KINDS), "count": random.randint(1, 50), "at": at, "officer": officer,
            "presence": random.randint(4, 18), "command": random.randint(0, 18), "lord": random.random() < .2,
            "wall": random.choice([0, 0, 0, 1, 2, 3]),
            "stats": [random.randint(6, 16) for _ in range(6)], "level": random.randint(0, 14),
            "ranged": random.randint(0, 14), "weapon": random.choice([*C.ARME]), "armor": random.choice([*C.ARMURE]),
            "shield": random.random() < .4, "quality": random.choice([0, 20, 50, 63, 100])}


def build(one, i):
    return Q.groupe(str(i), one["side"], one["kind"], one["count"], one["at"], "x" if one["officer"] else "",
                    one["presence"], one["command"], one["lord"], one["wall"], stats=one["stats"],
                    niveau=one["level"], arme=one["weapon"], armure=one["armor"], bouclier=one["shield"],
                    qualite=one["quality"], tir=one["ranged"])


def battle(seed):
    """Half of them are left to the habits, the others obey at random."""
    wild, chosen = random.random() < .7, random.random() < .5
    cells = [cell(x, r) for x in range(-5, 6) for r in range(-5, 6)]
    ground = {c: random.choice(COVERS) for c in cells if wild and random.random() < .5}
    free = [c for c in cells if not Q.ABRI[ground.get(c, "plain")].get("blocked")]
    sides = [random.randint(1, 4), random.randint(1, 4)]
    places = random.sample(free, sum(sides))
    setup = [group(int(i >= sides[0]), at) for i, at in enumerate(places)]
    postures = [random.choice([*C.POSTURE]) for _ in range(2)]
    b = Q.bataille([build(one, i) for i, one in enumerate(setup)], ground, seed)
    commands, reactions = [], []

    def react(b, g, d, o):
        usual = Q.reaction_de_groupe(b, g, d, o)
        reaction = usual
        if chosen:
            reaction = random.choice(C.possibles(d["m"], C.ACT["shoot" if o == "shoot" else "strike"]))
        reactions.append([usual, reaction])
        return reaction

    def decide(b, side):
        orders = Q.ordres_par_defaut(b, side, postures[side])
        usual = {int(n): [o, int(t)] for n, (o, t) in orders.items()}
        if chosen:
            for g in b["g"]:
                if g["camp"] == side and Q.actif(g) and random.random() < .7:
                    others = [z["nom"] for z in b["g"] if z["camp"] != side]
                    orders[g["nom"]] = (random.choice(ORDERS), random.choice([None, *others, *others]))
        return orders, usual

    while Q.tient(b, 0) and Q.tient(b, 1) and b["t"] < Q.G["max_turns"]:
        (one, usual), (other, usuals) = decide(b, 0), decide(b, 1)
        orders = {**one, **other}
        commands.append([{**usual, **usuals}, {int(n): [o, t and int(t)] for n, (o, t) in orders.items()}])
        Q.tour_bataille(b, orders, react)
    who = lambda name: None if name is None else int(name)
    return {"seed": seed, "groups": [{**one, "at": axial(one["at"])} for one in setup], "postures": postures,
            "ground": [[axial(c), s] for c, s in ground.items()], "commands": commands, "reactions": reactions,
            "log": [[e["t"], e["cle"], who(e["a"]), who(e["d"]), e.get("n")] for e in b["journal"]],
            "turns": b["t"], "drawn": b["h"].i, "tolls": [list(Q.bilan(b, side).values()) for side in (0, 1)],
            "end": [[g["n"], g["pv"], g["moral"], axial(g["case"]), g["deroute"], g["sorti"], bool(g["officier"]),
                     g["seigneur"]] for g in b["g"]]}


with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "groups.json"), "w") as out:
    out.write("[\n" + ",\n".join(json.dumps(battle(s), separators=(",", ":")) for s in range(1, 161)) + "\n]\n")
