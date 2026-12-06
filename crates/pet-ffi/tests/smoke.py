import sys; sys.path.insert(0, sys.argv[1])
from vox_pet import pet_core as pc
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

import json
from vox_pet import pet_api as pa
stats = {"food": 90_000, "energy": 80_000, "hygiene": 70_000, "happiness": 60_000}
view = {"urn": "urn:vox:pet:p1", "id": "p1", "name": "Pip", "name_state": "pending", "species": "sprout",
        "adopted_at": T0, "server_time": T0,
        "snapshot": {"stats": stats, "growth": 0, "bond": 0, "updated_at": T0,
                     "last_action": {"feed": None, "play": None, "clean": None, "rest": None, "pet": T0},
                     "neglected_since": None},
        "status": {"stats": stats, "stage": "egg", "mood": "content", "bond": 0}}
v = pa.decode_pet_view(json.dumps(view))
assert v.name_state == pa.NameState.PENDING and v.snapshot.last_action.pet == T0, v
refused = pa.decode_refusal(json.dumps({"error": "action_refused", "refused": {"reason": "cooldown", "ready_at": T0 + 5}, "pet": view}))
assert refused.ready_at == T0 + 5 and refused.pet.id == "p1", refused
assert json.loads(pa.encode_act(pa.Act(action=pc.Action.FEED))) == {"action": "feed"}
assert pa.pet_name_check("  Pip ") == "Pip"
try:
    pa.decode_pet_view("{}"); raise SystemExit("bad JSON read")
except pa.JsonError.Malformed: pass
print("api smoke ok")
