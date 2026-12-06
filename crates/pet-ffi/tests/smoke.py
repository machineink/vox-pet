import sys; sys.path.insert(0, sys.argv[1])
import pet_core as pc
HOUR = 3_600_000; T0 = 1_800_000_000_000
s = pc.species_starter("test")
egg = pc.pet_adopt(T0)
assert pc.pet_status(egg, s, T0).stage == pc.Stage.EGG
try:
    pc.pet_apply(egg, s, pc.Action.FEED, T0); raise SystemExit("egg fed")
except pc.ActionError.NotAvailable: pass
p = pc.pet_apply(egg, s, pc.Action.PET, T0)
try:
    pc.pet_apply(p, s, pc.Action.PET, T0 + 1); raise SystemExit("no cooldown")
except pc.ActionError.Cooldown as e:
    assert e.ready_at == T0 + 5 * 60_000, e.ready_at
hatch = T0 + s.stage_growth.egg
st = pc.pet_status(p, s, hatch + 2 * HOUR)
assert st.stage == pc.Stage.BABY and st.stats.food == 100_000 - 2 * s.decay_per_hour.food, st
print("ffi smoke ok:", st)
