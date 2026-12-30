"""Results of the reference (vie.py) that the Rust rules must give back.

python3 crates/shared/tests/data/people.py <folder of vie.py>
"""
import json
import os
import random
import sys

sys.path.insert(0, sys.argv[1])
import vie

random.seed(7)
draw = random.random
jobs = list(vie.JOB)
skills = list(vie.SK)
r6 = lambda v: float(f"{v:.12g}")


def practice():
    return {k: r6(15000 * draw() ** 4) for k in random.sample(skills, random.randint(0, 12))}


stats, learning, forgetting, working = [], [], [], []
for _ in range(30):
    draws = [r6(draw()) for _ in range(12)]
    birth = vie.naitre(iter(draws).__next__)
    age = r6(18 + 60 * draw())
    stats.append(dict(draws=draws, birth=birth, age=age, now=vie.stats_a(birth, age),
                      global_level=vie.niveau_global(age), caps={k: vie.plafond(k, birth) for k in skills}))
for _ in range(150):
    birth, age = vie.naitre(draw), r6(18 + 60 * draw())
    known, skill, job = practice(), random.choice(skills), random.choice(jobs)
    if job != "unknown" and draw() < .5:
        skill = random.choice([k for k in (vie.JOB[job]["main"], vie.JOB[job]["second"]) if k])
    master = [random.randint(4, 18), r6(20 * draw())] if draw() < .5 else None
    spent = r6(random.choice([.05, 1, 30, 3000]) * draw())
    after = dict(known)
    vie.apprendre(after, skill, spent, vie.stats_a(birth, age), job, master, birth)
    learning.append(dict(birth=birth, age=age, known=known, skill=skill, job=job, master=master, spent=spent,
                         after=after, knowledge=vie.savoir(known, skill, birth, age)))
for _ in range(100):
    best = r6(15000 * draw() ** 4)
    case = [r6(best * draw()), best, r6(60 * draw()), r6(10 * draw())]
    forgetting.append(dict(case=case, left=vie.oublier(*case)))
for _ in range(100):
    level, threshold, quality = r6(20 * draw()), random.randint(1, 15), r6(100 * draw())
    working.append(dict(level=level, threshold=threshold, quality=quality,
                        speed=vie.vitesse(level, 50, 0, 0, quality), made=vie.qualite(level, threshold, quality)))

with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "people.json"), "w") as file:
    lines = lambda rows: "[\n" + ",\n".join(json.dumps(row) for row in rows) + "\n]"
    file.write("{" + ",\n".join(f'"{k}": {lines(v)}' for k, v in dict(
        stats=stats, learning=learning, forgetting=forgetting, working=working).items()) + "}\n")
