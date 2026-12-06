//! vox.pet rules: stat decay, care actions, cooldowns and growth.
//!
//! This crate is the single source of truth for how a pet behaves. The
//! `vox-pet` server uses it to decide what is true, and every client (web via
//! WebAssembly, iOS, watchOS and Android via UniFFI) uses the same code to
//! predict what the server will say, so predictions and confirmations agree.
//!
//! Rules are pure functions of a stored [`Pet`] snapshot, a [`Species`] and a
//! time. Nothing here reads a clock: the caller passes `now`, and the server's
//! clock is the only one that counts.
//!
//! # Units
//!
//! * Time is Unix epoch milliseconds ([`Millis`]).
//! * Stats are milli-points from `0` to [`STAT_MAX`] (`100_000` = 100 points).
//!   Every stat means "how well cared for": 100 is full, 0 is empty.
//! * Decay rates are milli-points lost per hour.
//!
//! # Snapshots
//!
//! A stored [`Pet`] is a snapshot taken at [`Pet::updated_at`]. Reading a pet
//! never changes the snapshot: [`Pet::advance`] projects it to a later time.
//! The server stores a new snapshot only when an action is applied. Decay is
//! rounded down within each projection, so a pet projected in several steps can
//! be at most one milli-point per stat per step healthier than one projected in
//! a single step. Always project from the stored snapshot.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

use serde::{Deserialize, Serialize};

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!("pet_core");

#[cfg(feature = "uniffi")]
mod ffi;

/// Unix epoch milliseconds.
pub type Millis = i64;

/// The highest value of a stat, in milli-points.
pub const STAT_MAX: u32 = 100_000;

/// The highest bond value, in milli-points.
pub const BOND_MAX: u32 = 100_000;

/// One hour in milliseconds.
pub const HOUR: Millis = 3_600_000;

/// One minute in milliseconds.
pub const MINUTE: Millis = 60_000;

/// Below this value (in milli-points) a stat makes the pet sad.
pub const SAD_BELOW: u32 = 20_000;

/// At or above this value (in milli-points) on every stat the pet is happy.
pub const HAPPY_AT: u32 = 70_000;

/// A care stat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Stat {
    /// How fed the pet is.
    Food,
    /// How rested the pet is.
    Energy,
    /// How clean the pet is.
    Hygiene,
    /// How happy the pet is.
    Happiness,
}

impl Stat {
    /// Every stat, in storage order.
    pub const ALL: [Stat; 4] = [Stat::Food, Stat::Energy, Stat::Hygiene, Stat::Happiness];

    const fn index(self) -> usize {
        match self {
            Stat::Food => 0,
            Stat::Energy => 1,
            Stat::Hygiene => 2,
            Stat::Happiness => 3,
        }
    }
}

/// One value per [`Stat`], in milli-points (or milli-points per hour for rates).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Stats {
    /// See [`Stat::Food`].
    pub food: u32,
    /// See [`Stat::Energy`].
    pub energy: u32,
    /// See [`Stat::Hygiene`].
    pub hygiene: u32,
    /// See [`Stat::Happiness`].
    pub happiness: u32,
}

impl Stats {
    /// Every stat at the same value.
    pub const fn splat(value: u32) -> Self {
        Stats {
            food: value,
            energy: value,
            hygiene: value,
            happiness: value,
        }
    }

    /// The value of one stat.
    pub const fn get(&self, stat: Stat) -> u32 {
        self.as_array()[stat.index()]
    }

    /// Sets the value of one stat.
    pub fn set(&mut self, stat: Stat, value: u32) {
        let mut a = self.as_array();
        a[stat.index()] = value;
        *self = Stats::from_array(a);
    }

    /// The lowest stat value.
    pub fn min(&self) -> u32 {
        self.as_array().into_iter().min().unwrap_or(0)
    }

    const fn as_array(&self) -> [u32; 4] {
        [self.food, self.energy, self.hygiene, self.happiness]
    }

    const fn from_array(a: [u32; 4]) -> Self {
        Stats {
            food: a[0],
            energy: a[1],
            hygiene: a[2],
            happiness: a[3],
        }
    }
}

/// A growth stage.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Stage {
    /// Not hatched. Stats do not decay; only [`Action::Pet`] is available.
    Egg,
    /// First stage after hatching.
    Baby,
    /// Second stage.
    Child,
    /// Third stage.
    Teen,
    /// Fully grown.
    Adult,
}

/// How the pet feels right now. Derived, never stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Mood {
    /// Every stat at or above [`HAPPY_AT`].
    Happy,
    /// Neither happy nor sad.
    Content,
    /// A stat is below [`SAD_BELOW`], or the pet is neglected but not yet dormant.
    Sad,
    /// Neglected for [`Species::dormant_after`]: asleep and not growing. Any
    /// care that lifts food or happiness wakes it. A pet never dies.
    Dormant,
}

/// A care action.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Enum))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum Action {
    /// Raises food.
    Feed,
    /// Raises happiness; costs energy and some food.
    Play,
    /// Raises hygiene.
    Clean,
    /// Raises energy.
    Rest,
    /// Raises happiness a little and builds bond. The only action for an egg.
    Pet,
}

impl Action {
    /// Every action, in storage order.
    pub const ALL: [Action; 5] = [
        Action::Feed,
        Action::Play,
        Action::Clean,
        Action::Rest,
        Action::Pet,
    ];
}

/// What an action does.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Effect {
    /// Change to each stat, in milli-points. Results are clamped to `0..=STAT_MAX`.
    pub food: i32,
    /// See `food`.
    pub energy: i32,
    /// See `food`.
    pub hygiene: i32,
    /// See `food`.
    pub happiness: i32,
    /// Bond gained, in milli-points.
    pub bond: u32,
    /// Time before the same action can be used again.
    pub cooldown: Millis,
}

impl Effect {
    const fn delta(&self, stat: Stat) -> i32 {
        match stat {
            Stat::Food => self.food,
            Stat::Energy => self.energy,
            Stat::Hygiene => self.hygiene,
            Stat::Happiness => self.happiness,
        }
    }
}

/// Growth time needed to leave each stage before [`Stage::Adult`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct StageGrowth {
    /// Time to hatch.
    pub egg: Millis,
    /// Time as a baby.
    pub baby: Millis,
    /// Time as a child.
    pub child: Millis,
    /// Time as a teen.
    pub teen: Millis,
}

impl StageGrowth {
    /// The steps in stage order.
    pub const fn as_array(&self) -> [Millis; 4] {
        [self.egg, self.baby, self.child, self.teen]
    }

    /// Growth needed to become an adult.
    pub fn total(&self) -> Millis {
        self.as_array().iter().fold(0, |a, b| a.saturating_add(*b))
    }
}

/// One [`Effect`] per [`Action`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Effects {
    /// See [`Action::Feed`].
    pub feed: Effect,
    /// See [`Action::Play`].
    pub play: Effect,
    /// See [`Action::Clean`].
    pub clean: Effect,
    /// See [`Action::Rest`].
    pub rest: Effect,
    /// See [`Action::Pet`].
    pub pet: Effect,
}

impl Effects {
    /// The effect of one action.
    pub const fn get(&self, action: Action) -> &Effect {
        match action {
            Action::Feed => &self.feed,
            Action::Play => &self.play,
            Action::Clean => &self.clean,
            Action::Rest => &self.rest,
            Action::Pet => &self.pet,
        }
    }
}

/// When each [`Action`] was last applied, if ever.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct LastActions {
    /// See [`Action::Feed`].
    #[cfg_attr(feature = "wasm", tsify(type = "Millis | null"))]
    pub feed: Option<Millis>,
    /// See [`Action::Play`].
    #[cfg_attr(feature = "wasm", tsify(type = "Millis | null"))]
    pub play: Option<Millis>,
    /// See [`Action::Clean`].
    #[cfg_attr(feature = "wasm", tsify(type = "Millis | null"))]
    pub clean: Option<Millis>,
    /// See [`Action::Rest`].
    #[cfg_attr(feature = "wasm", tsify(type = "Millis | null"))]
    pub rest: Option<Millis>,
    /// See [`Action::Pet`].
    #[cfg_attr(feature = "wasm", tsify(type = "Millis | null"))]
    pub pet: Option<Millis>,
}

impl LastActions {
    /// When an action was last applied.
    pub const fn get(&self, action: Action) -> Option<Millis> {
        match action {
            Action::Feed => self.feed,
            Action::Play => self.play,
            Action::Clean => self.clean,
            Action::Rest => self.rest,
            Action::Pet => self.pet,
        }
    }

    /// Records when an action was applied.
    pub fn set(&mut self, action: Action, at: Option<Millis>) {
        let slot = match action {
            Action::Feed => &mut self.feed,
            Action::Play => &mut self.play,
            Action::Clean => &mut self.clean,
            Action::Rest => &mut self.rest,
            Action::Pet => &mut self.pet,
        };
        *slot = at;
    }
}

/// The rules that differ between species. Shipped with each species pack.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Species {
    /// Pack id of the species.
    pub id: String,
    /// Milli-points lost per hour, per stat. Zero means the stat never decays.
    pub decay_per_hour: Stats,
    /// Growth time needed to leave each stage. Growth only accrues while the
    /// pet is not dormant.
    pub stage_growth: StageGrowth,
    /// How long food and happiness must both be empty before the pet goes dormant.
    pub dormant_after: Millis,
    /// What each action does.
    pub effects: Effects,
}

impl Species {
    /// Balanced defaults for alpha starter species: a pet that is fed twice a
    /// day and played with daily stays content, and reaches adult in about
    /// 18 days of growth.
    pub fn starter(id: impl Into<String>) -> Self {
        Species {
            id: id.into(),
            decay_per_hour: Stats {
                food: 5_000,
                energy: 3_000,
                hygiene: 2_500,
                happiness: 3_500,
            },
            stage_growth: StageGrowth {
                egg: 12 * HOUR,
                baby: 3 * 24 * HOUR,
                child: 7 * 24 * HOUR,
                teen: 18 * 24 * HOUR,
            },
            dormant_after: 24 * HOUR,
            effects: Effects {
                feed: Effect {
                    food: 35_000,
                    energy: 0,
                    hygiene: -2_000,
                    happiness: 3_000,
                    bond: 500,
                    cooldown: HOUR,
                },
                play: Effect {
                    food: -5_000,
                    energy: -10_000,
                    hygiene: -5_000,
                    happiness: 30_000,
                    bond: 1_500,
                    cooldown: 30 * MINUTE,
                },
                clean: Effect {
                    food: 0,
                    energy: 0,
                    hygiene: 50_000,
                    happiness: 2_000,
                    bond: 300,
                    cooldown: 2 * HOUR,
                },
                rest: Effect {
                    food: 0,
                    energy: 50_000,
                    hygiene: 0,
                    happiness: 0,
                    bond: 200,
                    cooldown: 3 * HOUR,
                },
                pet: Effect {
                    food: 0,
                    energy: 0,
                    hygiene: 0,
                    happiness: 8_000,
                    bond: 1_000,
                    cooldown: 5 * MINUTE,
                },
            },
        }
    }

    /// The effect of an action for this species.
    pub const fn effect(&self, action: Action) -> &Effect {
        self.effects.get(action)
    }

    /// The stage reached after this much growth.
    pub fn stage_for(&self, growth: Millis) -> Stage {
        let mut needed: Millis = 0;
        for (i, step) in self.stage_growth.as_array().iter().enumerate() {
            needed = needed.saturating_add(*step);
            if growth < needed {
                return [Stage::Egg, Stage::Baby, Stage::Child, Stage::Teen][i];
            }
        }
        Stage::Adult
    }

    fn hatch_growth(&self) -> Millis {
        self.stage_growth.egg
    }
}

/// A stored pet snapshot.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Pet {
    /// Stats at `updated_at`.
    pub stats: Stats,
    /// Growth accrued by `updated_at`.
    pub growth: Millis,
    /// Bond with the owner, in milli-points. Never decays.
    pub bond: u32,
    /// When food and happiness were both first empty, if they still are.
    #[cfg_attr(feature = "wasm", tsify(type = "Millis | null"))]
    pub neglected_since: Option<Millis>,
    /// When each action was last applied.
    pub last_action: LastActions,
    /// Time of this snapshot.
    pub updated_at: Millis,
}

/// Why an action was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "reason")]
#[cfg_attr(feature = "uniffi", derive(uniffi::Error))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub enum ActionError {
    /// The action is still cooling down.
    Cooldown {
        /// When the action can be used again.
        ready_at: Millis,
    },
    /// The action is not available at this stage (an egg can only be petted).
    NotAvailable,
    /// `now` is before the snapshot. Usually a client clock behind the server's.
    BeforeSnapshot,
}

impl core::fmt::Display for ActionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            ActionError::Cooldown { ready_at } => {
                write!(f, "action is cooling down until {ready_at}")
            }
            ActionError::NotAvailable => f.write_str("action is not available at this stage"),
            ActionError::BeforeSnapshot => f.write_str("time is before the pet's last update"),
        }
    }
}

impl std::error::Error for ActionError {}

/// A pet as it is at some moment: what clients show.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "uniffi", derive(uniffi::Record))]
#[cfg_attr(feature = "wasm", derive(tsify::Tsify))]
#[cfg_attr(feature = "openapi", derive(utoipa::ToSchema))]
pub struct Status {
    /// Current stats.
    pub stats: Stats,
    /// Current stage.
    pub stage: Stage,
    /// Current mood.
    pub mood: Mood,
    /// Current bond.
    pub bond: u32,
}

impl Pet {
    /// A new egg adopted at `now`, with every stat full.
    pub fn adopt(now: Millis) -> Self {
        Pet {
            stats: Stats::splat(STAT_MAX),
            growth: 0,
            bond: 0,
            neglected_since: None,
            last_action: LastActions::default(),
            updated_at: now,
        }
    }

    /// The pet's stage in this snapshot.
    pub fn stage(&self, species: &Species) -> Stage {
        species.stage_for(self.growth)
    }

    /// Projects the snapshot to `now`. A `now` at or before the snapshot
    /// returns it unchanged: time never runs backwards for a pet.
    pub fn advance(&self, species: &Species, now: Millis) -> Pet {
        if now <= self.updated_at {
            return self.clone();
        }
        let mut next = self.clone();
        next.updated_at = now;

        // Eggs neither decay nor go dormant; they hatch once growth is reached.
        let hatch_at = self.hatch_at(species);
        let decay_from = hatch_at.max(self.updated_at);

        if now > decay_from {
            let elapsed = now - decay_from;
            for stat in Stat::ALL {
                let lost = decayed(species.decay_per_hour.get(stat), elapsed);
                next.stats
                    .set(stat, self.stats.get(stat).saturating_sub(lost));
            }
        }

        let neglected_since = self.neglected_since.or_else(|| {
            let t = self.time_until_neglected(species, decay_from)?;
            (t <= now).then_some(t)
        });
        next.neglected_since = neglected_since;

        let dormant_at = neglected_since.map(|t| t.saturating_add(species.dormant_after));
        let grow_until = dormant_at.map_or(now, |d| d.min(now));
        next.growth = self
            .growth
            .saturating_add((grow_until - self.updated_at).max(0));
        next
    }

    /// The pet as it is at `now`.
    pub fn status(&self, species: &Species, now: Millis) -> Status {
        let p = self.advance(species, now);
        let mood = match p.neglected_since {
            Some(t) if now >= t.saturating_add(species.dormant_after) => Mood::Dormant,
            Some(_) => Mood::Sad,
            None if p.stats.min() < SAD_BELOW => Mood::Sad,
            None if p.stats.min() >= HAPPY_AT => Mood::Happy,
            None => Mood::Content,
        };
        Status {
            stats: p.stats,
            stage: p.stage(species),
            mood,
            bond: p.bond,
        }
    }

    /// When `action` can next be used, given the snapshot. `None` means now.
    pub fn ready_at(&self, species: &Species, action: Action) -> Option<Millis> {
        self.last_action
            .get(action)
            .map(|t| t.saturating_add(species.effect(action).cooldown))
    }

    /// Applies a care action at `now` and returns the new snapshot.
    pub fn apply(
        &self,
        species: &Species,
        action: Action,
        now: Millis,
    ) -> Result<Pet, ActionError> {
        if now < self.updated_at {
            return Err(ActionError::BeforeSnapshot);
        }
        let mut p = self.advance(species, now);
        if p.stage(species) == Stage::Egg && action != Action::Pet {
            return Err(ActionError::NotAvailable);
        }
        if let Some(ready_at) = p.ready_at(species, action)
            && now < ready_at
        {
            return Err(ActionError::Cooldown { ready_at });
        }

        let effect = species.effect(action);
        for stat in Stat::ALL {
            let value = i64::from(p.stats.get(stat)) + i64::from(effect.delta(stat));
            // Clamped to 0..=STAT_MAX, so the cast cannot truncate.
            p.stats
                .set(stat, value.clamp(0, i64::from(STAT_MAX)) as u32);
        }
        p.bond = p.bond.saturating_add(effect.bond).min(BOND_MAX);
        if p.stats.food > 0 || p.stats.happiness > 0 {
            p.neglected_since = None;
        }
        p.last_action.set(action, Some(now));
        Ok(p)
    }

    /// The first time after `now` at which any stat drops below `threshold`
    /// (milli-points), for scheduling a reminder. Stats already below it are
    /// ignored. `None` if no stat will cross it.
    pub fn next_below(&self, species: &Species, threshold: u32, now: Millis) -> Option<Millis> {
        let p = self.advance(species, now);
        let from = p.hatch_at(species).max(p.updated_at);
        Stat::ALL
            .into_iter()
            .filter_map(|stat| {
                let value = p.stats.get(stat);
                if value < threshold {
                    return None;
                }
                Some(from + time_to_lose(species.decay_per_hour.get(stat), value - threshold + 1)?)
            })
            .min()
    }

    /// When the egg hatches (or hatched), measured from this snapshot.
    fn hatch_at(&self, species: &Species) -> Millis {
        let remaining = (species.hatch_growth() - self.growth).max(0);
        self.updated_at.saturating_add(remaining)
    }

    /// When food and happiness both reach zero, decaying from `from`.
    fn time_until_neglected(&self, species: &Species, from: Millis) -> Option<Millis> {
        let food = time_to_lose(species.decay_per_hour.food, self.stats.food)?;
        let happiness = time_to_lose(species.decay_per_hour.happiness, self.stats.happiness)?;
        Some(from.saturating_add(food.max(happiness)))
    }
}

/// Milli-points lost over `elapsed` at `rate` per hour, rounded down.
fn decayed(rate: u32, elapsed: Millis) -> u32 {
    let lost = u128::from(rate) * elapsed.max(0) as u128 / HOUR as u128;
    lost.min(u128::from(u32::MAX)) as u32
}

/// Shortest time after which `decayed(rate, t) >= amount`. `None` if `rate` is 0.
fn time_to_lose(rate: u32, amount: u32) -> Option<Millis> {
    if amount == 0 {
        return Some(0);
    }
    if rate == 0 {
        return None;
    }
    let t = (u128::from(amount) * HOUR as u128).div_ceil(u128::from(rate));
    Some(t.min(Millis::MAX as u128) as Millis)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_to_lose_is_the_inverse_of_decayed() {
        for rate in [1, 7, 3_000, 5_000, 99_999] {
            for amount in [1, 2, 999, 20_000, 100_000] {
                let t = time_to_lose(rate, amount).unwrap();
                assert!(decayed(rate, t) >= amount, "rate {rate} amount {amount}");
                assert!(decayed(rate, t - 1) < amount, "rate {rate} amount {amount}");
            }
        }
    }
}
