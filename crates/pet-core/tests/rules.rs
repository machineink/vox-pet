use pet_core::*;

const T0: Millis = 1_800_000_000_000;

fn species() -> Species {
    Species::starter("test")
}

/// A pet that has just hatched at T0 with full stats.
fn hatched() -> Pet {
    let s = species();
    Pet {
        growth: s.stage_growth.egg,
        ..Pet::adopt(T0)
    }
}

#[test]
fn adopted_pet_is_a_full_egg() {
    let p = Pet::adopt(T0);
    let st = p.status(&species(), T0);
    assert_eq!(st.stage, Stage::Egg);
    assert_eq!(st.stats, Stats::splat(STAT_MAX));
    assert_eq!(st.mood, Mood::Happy);
}

#[test]
fn eggs_do_not_decay_and_hatch_on_time() {
    let s = species();
    let p = Pet::adopt(T0);
    let before = p.status(&s, T0 + s.stage_growth.egg - 1);
    assert_eq!(before.stage, Stage::Egg);
    assert_eq!(before.stats, Stats::splat(STAT_MAX));

    let hatch = T0 + s.stage_growth.egg;
    assert_eq!(p.status(&s, hatch).stage, Stage::Baby);
    // Decay starts at hatch, not at adoption.
    let later = p.status(&s, hatch + HOUR);
    assert_eq!(later.stats.food, STAT_MAX - s.decay_per_hour.food);
}

#[test]
fn stats_decay_by_rate() {
    let s = species();
    let p = hatched().advance(&s, T0 + 2 * HOUR);
    assert_eq!(p.stats.food, STAT_MAX - 2 * s.decay_per_hour.food);
    assert_eq!(p.stats.energy, STAT_MAX - 2 * s.decay_per_hour.energy);
    assert_eq!(p.stats.hygiene, STAT_MAX - 2 * s.decay_per_hour.hygiene);
    assert_eq!(p.stats.happiness, STAT_MAX - 2 * s.decay_per_hour.happiness);
}

#[test]
fn stats_never_go_below_zero() {
    let s = species();
    let p = hatched().advance(&s, T0 + 365 * 24 * HOUR);
    assert_eq!(p.stats, Stats::default());
}

#[test]
fn time_never_runs_backwards() {
    let s = species();
    let p = hatched();
    assert_eq!(p.advance(&s, T0 - HOUR), p);
    assert_eq!(
        p.apply(&s, Action::Pet, T0 - 1),
        Err(ActionError::BeforeSnapshot)
    );
}

#[test]
fn stepwise_projection_stays_within_rounding() {
    let s = species();
    let p = hatched();
    let once = p.advance(&s, T0 + 10 * HOUR + 1234);
    let mut stepped = p.clone();
    let mut steps = 0;
    for t in (T0..=T0 + 10 * HOUR + 1234).step_by(777_777) {
        stepped = stepped.advance(&s, t);
        steps += 1;
    }
    stepped = stepped.advance(&s, T0 + 10 * HOUR + 1234);
    for stat in Stat::ALL {
        let diff = stepped.stats.get(stat) - once.stats.get(stat);
        assert!(diff <= steps + 1, "{stat:?} drifted {diff}");
    }
    assert_eq!(stepped.growth, once.growth);
}

#[test]
fn feeding_raises_food_and_clamps() {
    let s = species();
    let p = hatched().advance(&s, T0 + 4 * HOUR);
    let fed = p.apply(&s, Action::Feed, T0 + 4 * HOUR).unwrap();
    assert_eq!(fed.stats.food, (p.stats.food + 35_000).min(STAT_MAX));
    assert_eq!(fed.updated_at, T0 + 4 * HOUR);
    assert_eq!(fed.bond, 500);

    let full = hatched().apply(&s, Action::Feed, T0).unwrap();
    assert_eq!(full.stats.food, STAT_MAX);
}

#[test]
fn negative_effects_clamp_at_zero() {
    let s = species();
    let mut p = hatched();
    p.stats.energy = 3_000;
    let played = p.apply(&s, Action::Play, T0).unwrap();
    assert_eq!(played.stats.energy, 0);
}

#[test]
fn cooldowns_block_repeats_until_ready() {
    let s = species();
    let p = hatched().apply(&s, Action::Feed, T0).unwrap();
    assert_eq!(
        p.apply(&s, Action::Feed, T0 + HOUR - 1),
        Err(ActionError::Cooldown {
            ready_at: T0 + HOUR
        })
    );
    assert!(p.apply(&s, Action::Feed, T0 + HOUR).is_ok());
    // Other actions have their own cooldowns.
    assert!(p.apply(&s, Action::Play, T0 + 1).is_ok());
}

#[test]
fn eggs_can_only_be_petted() {
    let s = species();
    let egg = Pet::adopt(T0);
    for action in [Action::Feed, Action::Play, Action::Clean, Action::Rest] {
        assert_eq!(
            egg.apply(&s, action, T0),
            Err(ActionError::NotAvailable),
            "{action:?}"
        );
    }
    let petted = egg.apply(&s, Action::Pet, T0).unwrap();
    assert_eq!(petted.bond, 1_000);
}

#[test]
fn moods_follow_stats() {
    let s = species();
    let mut p = hatched();
    assert_eq!(p.status(&s, T0).mood, Mood::Happy);
    p.stats.hygiene = HAPPY_AT - 1;
    assert_eq!(p.status(&s, T0).mood, Mood::Content);
    p.stats.hygiene = SAD_BELOW - 1;
    assert_eq!(p.status(&s, T0).mood, Mood::Sad);
}

#[test]
fn neglect_makes_a_pet_sad_then_dormant_and_stops_growth() {
    let s = species();
    let p = hatched();
    // Food empties after 20h, happiness after ~28.6h: neglected from then.
    let neglected =
        T0 + (STAT_MAX as u64 * HOUR as u64).div_ceil(s.decay_per_hour.happiness as u64) as i64;
    let a = p.advance(&s, neglected);
    assert_eq!(a.neglected_since, Some(neglected));
    assert_eq!(p.status(&s, neglected).mood, Mood::Sad);

    let dormant = neglected + s.dormant_after;
    assert_eq!(p.status(&s, dormant - 1).mood, Mood::Sad);
    assert_eq!(p.status(&s, dormant).mood, Mood::Dormant);

    // Growth stops at the moment the pet went dormant.
    let much_later = p.advance(&s, dormant + 30 * 24 * HOUR);
    assert_eq!(much_later.growth, p.growth + (dormant - T0));
    assert_eq!(p.status(&s, dormant + 30 * 24 * HOUR).mood, Mood::Dormant);
}

#[test]
fn care_wakes_a_dormant_pet_and_growth_resumes() {
    let s = species();
    let now = T0 + 10 * 24 * HOUR;
    let p = hatched().advance(&s, now);
    assert_eq!(hatched().status(&s, now).mood, Mood::Dormant);

    let fed = p.apply(&s, Action::Feed, now).unwrap();
    assert_eq!(fed.neglected_since, None);
    assert_ne!(fed.status(&s, now).mood, Mood::Dormant);
    let later = fed.advance(&s, now + HOUR);
    assert_eq!(later.growth, fed.growth + HOUR);
}

#[test]
fn a_cared_for_pet_reaches_adult() {
    let s = species();
    let total: Millis = s.stage_growth.total();
    let mut p = Pet::adopt(T0);
    let mut t = T0;
    // Care every 4 hours with whatever is ready.
    while t < T0 + total + HOUR {
        t += 4 * HOUR;
        for action in Action::ALL {
            if let Ok(next) = p.apply(&s, action, t) {
                p = next;
            }
        }
        assert_ne!(
            p.status(&s, t).mood,
            Mood::Dormant,
            "dormant at {}h",
            (t - T0) / HOUR
        );
    }
    assert_eq!(p.status(&s, t).stage, Stage::Adult);
}

#[test]
fn stages_follow_growth_thresholds() {
    let s = species();
    let mut edge: Millis = 0;
    let stages = [Stage::Egg, Stage::Baby, Stage::Child, Stage::Teen];
    for (i, step) in s.stage_growth.as_array().iter().enumerate() {
        assert_eq!(s.stage_for(edge), stages[i]);
        edge += step;
        assert_eq!(s.stage_for(edge - 1), stages[i]);
    }
    assert_eq!(s.stage_for(edge), Stage::Adult);
}

#[test]
fn next_below_finds_the_first_crossing() {
    let s = species();
    let p = hatched();
    let t = p.next_below(&s, 30_000, T0).unwrap();
    // Food decays fastest: 70 points at 5 per hour = 14h, plus one milli-point.
    assert!(p.status(&s, t).stats.food < 30_000);
    assert!(p.status(&s, t - 1).stats.food >= 30_000);
    for stat in Stat::ALL {
        assert!(p.status(&s, t - 1).stats.get(stat) >= 30_000);
    }

    // For an egg, the clock starts at hatch.
    let egg = Pet::adopt(T0);
    assert_eq!(
        egg.next_below(&s, 30_000, T0).unwrap(),
        t + s.stage_growth.egg
    );

    // Nothing to report when every stat is already below.
    let empty = p.advance(&s, T0 + 100 * HOUR);
    assert_eq!(empty.next_below(&s, 30_000, T0 + 100 * HOUR), None);
}

#[test]
fn snapshots_round_trip_as_json() {
    let s = species();
    let p = hatched().apply(&s, Action::Feed, T0 + HOUR).unwrap();
    let json = serde_json::to_string(&p).unwrap();
    assert_eq!(serde_json::from_str::<Pet>(&json).unwrap(), p);

    let err = serde_json::to_value(ActionError::Cooldown { ready_at: 5 }).unwrap();
    assert_eq!(
        err,
        serde_json::json!({"reason": "cooldown", "ready_at": 5})
    );

    let sp = serde_json::to_string(&s).unwrap();
    assert_eq!(serde_json::from_str::<Species>(&sp).unwrap(), s);
}
