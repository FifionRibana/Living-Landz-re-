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

slugs, moods, tables, conditions = [n["slug"] for n in vie.BESOINS], [], [], []
share = lambda: random.choice([0, 1, r6(draw())])
for _ in range(120):
    sat, rank, settler, ration = {k: share() for k in slugs}, random.choice(vie.RANGS), draw() < .3, share()
    bonus = random.choice([0, 4, -10])
    aimed = vie.bonheur_vise(sat, rank, bonus, colon=settler, ration=ration)
    happiness, days, unhappy, there = r6(100 * draw()), r6(10 * draw()), r6(14 * draw()), random.randint(1, 12)
    moods.append(dict(sat=sat, rank=vie.RANGS.index(rank), settler=settler, bonus=bonus, ration=ration, aimed=aimed,
                      happiness=happiness, days=days, after=vie.bonheur_suit(happiness, aimed, days),
                      unhappy=unhappy, there=there, leaves=vie.part(unhappy, there)))
for ration in (0, .2, .5, 1, 1.5):
    tables += [dict(ration=ration, kinds=kinds, worth=vie.table(ration, kinds, 1)) for kinds in range(7)]
for _ in range(200):
    happiness, fatigue, stress = (r6(100 * draw()) for _ in range(3))
    who, hours, level, resting = vie.naitre(draw), r6(12 * draw()), r6(20 * draw()), draw() < .5
    works, soothed, shock = draw() < .5, draw() < .5, random.choice([0, 0, 20])
    conditions.append(dict(
        happiness=happiness, fatigue=fatigue, stress=stress, stats=who, hours=hours, level=level,
        resting=resting, works=works, soothed=soothed, shock=shock,
        fatigue_after=vie.fatigue_apres(fatigue, hours, works, who),
        stress_after=vie.stress_apres(stress, hours, works, happiness, who, 0, soothed),
        shocked=vie.stress_apres(stress, 0, True, happiness, who, shock),
        speed=vie.vitesse(level, happiness, stress, fatigue), refusal=vie.palier(stress)["refuse"],
        needs_rest=bool(vie.se_repose(resting, fatigue, stress)),
        breaking=vie.craque(who, happiness), virtue=vie.vertu(who)))

families, deaths = [], []
for _ in range(60):
    father, mother, draws = vie.naitre(draw), vie.naitre(draw), [r6(draw()) for _ in range(12)]
    families.append(dict(father=father, mother=mother, draws=draws,
                         child=vie.heriter(father, mother, iter(draws).__next__)))
for _ in range(60):
    age = r6(40 + 60 * draw())
    deaths.append(dict(age=age, chance=vie.meurt(age)))

with open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "people.json"), "w") as file:
    lines = lambda rows: "[\n" + ",\n".join(json.dumps(row) for row in rows) + "\n]"
    file.write("{" + ",\n".join(f'"{k}": {lines(v)}' for k, v in dict(
        stats=stats, learning=learning, forgetting=forgetting, working=working,
        moods=moods, tables=tables, conditions=conditions, families=families, deaths=deaths).items()) + "}\n")
