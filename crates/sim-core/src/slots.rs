//! Airport slots at coordinated airports (gameplay design doc, "Airport
//! management").
//!
//! The busiest airports (`slots.coordinated_max_rank`) are coordinated: an
//! airline needs one slot for every weekly movement, a departure or an
//! arrival, that its open routes schedule there. A route stop that ends a
//! route takes two movements per round trip; an intermediate stop takes four.
//!
//! * **Ad hoc**: a command that schedules more movements than the airline
//!   holds takes free slots from the airport's pool at once, or fails with
//!   [`CommandError::NoSlots`] when the pool is short.
//! * **Seasons**: two per year, starting in `slots.season_start_months`. In
//!   stage 10 of every turn each holding records how much of it the
//!   airline's schedule used. At the end of a season a holding used less
//!   than `slots.use_threshold` of the time shrinks to its average use (but
//!   never below what the schedule needs now); the rest goes back to the pool.
//! * **Requests**: [`Command::RequestSlots`] queues slots for the next
//!   season. At the season start the pool is shared out, new entrants
//!   (holding fewer than `slots.new_entrant_max_movements` there) first, up
//!   to `slots.new_entrant_pool_share` of it; then everyone, pro rata.
//!
//! Slots are free: their cost is the scarcity. Uncoordinated airports need none.
//!
//! [`Command::RequestSlots`]: crate::command::Command::RequestSlots

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::calendar::GameDate;
use crate::command::CommandError;
use crate::game_data::GameData;
use crate::ids::{AirlineId, AirportId};
use crate::report::TurnEvent;
use crate::world::World;

/// Slot state of every coordinated airport.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct SlotState {
    /// Whether slots are enforced. Off while a scenario is built, until
    /// [`grandfather`] runs.
    pub enabled: bool,
    /// Turns of the current season recorded so far.
    pub season_turns: u32,
    /// Coordinated airports with any holding or request, by airport ID.
    pub airports: Vec<AirportSlots>,
}

impl SlotState {
    /// Whether slots are off (skipped when serialising, so older worlds hash the same).
    pub fn is_off(&self) -> bool {
        !self.enabled && self.airports.is_empty()
    }

    /// The slots of one airport, if any airline holds or asked for some there.
    pub fn airport(&self, airport: AirportId) -> Option<&AirportSlots> {
        self.airports
            .binary_search_by_key(&airport, |a| a.airport)
            .ok()
            .map(|i| &self.airports[i])
    }

    /// The slots of one airport, created with `capacity` when missing.
    fn airport_mut(&mut self, airport: AirportId, capacity: u32) -> &mut AirportSlots {
        let index = match self.airports.binary_search_by_key(&airport, |a| a.airport) {
            Ok(i) => i,
            Err(i) => {
                self.airports.insert(
                    i,
                    AirportSlots {
                        airport,
                        capacity_weekly_movements: capacity,
                        holdings: Vec::new(),
                    },
                );
                i
            }
        };
        &mut self.airports[index]
    }
}

/// Slots of one coordinated airport.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AirportSlots {
    /// The airport.
    pub airport: AirportId,
    /// Weekly movements the game's airlines can share. Unit: movements per week.
    pub capacity_weekly_movements: u32,
    /// Each airline's holding, by airline ID.
    pub holdings: Vec<SlotHolding>,
}

impl AirportSlots {
    /// Slots held by all airlines. Unit: weekly movements.
    pub fn held(&self) -> u32 {
        self.holdings.iter().map(|h| h.weekly_movements).sum()
    }

    /// Free slots in the pool. Unit: weekly movements.
    pub fn pool(&self) -> u32 {
        self.capacity_weekly_movements.saturating_sub(self.held())
    }

    /// One airline's holding, if it has one.
    pub fn holding(&self, airline: AirlineId) -> Option<&SlotHolding> {
        self.holdings.iter().find(|h| h.airline == airline)
    }

    fn holding_mut(&mut self, airline: AirlineId) -> &mut SlotHolding {
        let index = match self.holdings.binary_search_by_key(&airline, |h| h.airline) {
            Ok(i) => i,
            Err(i) => {
                self.holdings.insert(
                    i,
                    SlotHolding {
                        airline,
                        weekly_movements: 0,
                        requested_movements: 0,
                        used_movement_turns: 0,
                        held_movement_turns: 0,
                    },
                );
                i
            }
        };
        &mut self.holdings[index]
    }
}

/// One airline's slots at one airport.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SlotHolding {
    /// The airline.
    pub airline: AirlineId,
    /// Slots held. Unit: weekly movements.
    pub weekly_movements: u32,
    /// Extra slots asked for at the next season start. Unit: weekly movements.
    pub requested_movements: u32,
    /// Sum over this season's turns of the held slots the schedule used.
    pub used_movement_turns: u32,
    /// Sum over this season's turns of the slots held.
    pub held_movement_turns: u32,
}

impl SlotHolding {
    /// Share of the held slots used so far this season, if any were held.
    /// Unit: basis points.
    pub fn use_bp(&self) -> Option<u32> {
        (self.held_movement_turns > 0)
            .then(|| (u64::from(self.used_movement_turns) * 10000 / u64::from(self.held_movement_turns)) as u32)
    }
}

/// Whether an airport is coordinated (needs slots).
pub fn is_coordinated(data: &GameData, airport: AirportId) -> bool {
    let rank = data.airport_importance[airport.index()].rank;
    rank >= 1 && rank <= data.rules.slots.coordinated_max_rank
}

/// Weekly movements an airline's open routes schedule at each airport, at
/// the busier season's frequency for seasonal schedules.
///
/// # Returns
/// Movements per airport, every airport the airline serves; coordinated or not.
pub fn airline_movements(world: &World, airline: AirlineId) -> BTreeMap<AirportId, u32> {
    let mut movements = BTreeMap::new();
    for route in world.open_routes(airline) {
        let trips = route.peak_weekly_round_trips();
        let last = route.stops.len() - 1;
        for (i, &stop) in route.stops.iter().enumerate() {
            let per_trip = if i == 0 || i == last { 2 } else { 4 };
            *movements.entry(stop).or_default() += per_trip * trips;
        }
    }
    movements
}

/// Movements at coordinated airports only.
fn coordinated_movements(world: &World, data: &GameData, airline: AirlineId) -> BTreeMap<AirportId, u32> {
    let mut movements = airline_movements(world, airline);
    movements.retain(|&airport, _| is_coordinated(data, airport));
    movements
}

/// Turns slots on and gives every airline the slots its schedule uses now
/// ("grandfather rights").
///
/// Each coordinated airport's capacity becomes at least
/// `slots.capacity_weekly_movements` and at least the slots held times
/// `1 + slots.start_headroom`. Running it again only adds what is missing.
pub fn grandfather(world: &mut World, data: &GameData) {
    let rules = &data.rules.slots;
    let airlines: Vec<AirlineId> = world
        .airlines
        .iter()
        .filter(|a| !a.bankrupt && !a.dissolved)
        .map(|a| a.id)
        .collect();
    for airline in airlines {
        for (airport, movements) in coordinated_movements(world, data, airline) {
            let slots = world.slots.airport_mut(airport, rules.capacity_weekly_movements);
            let holding = slots.holding_mut(airline);
            holding.weekly_movements = holding.weekly_movements.max(movements);
        }
    }
    for slots in &mut world.slots.airports {
        let floor = (f64::from(slots.held()) * (1.0 + rules.start_headroom)).ceil() as u32;
        slots.capacity_weekly_movements = slots
            .capacity_weekly_movements
            .max(rules.capacity_weekly_movements)
            .max(floor);
    }
    world.slots.enabled = true;
}

/// Gives an airline the slots a command made it need, from the pools.
///
/// Only airports where the command raised the airline's movements are
/// checked, so a schedule that was already short does
/// not block unrelated commands.
///
/// # Arguments
/// * `is_strict` - Whether a shortfall the pool cannot cover is an error;
///   otherwise the airline takes what is free and stays short.
///
/// # Errors
/// [`CommandError::NoSlots`] for the first airport whose pool cannot cover the shortfall.
pub(crate) fn take_needed(
    before: &World,
    world: &mut World,
    data: &GameData,
    airline: AirlineId,
    is_strict: bool,
) -> Result<(), CommandError> {
    if !world.slots.enabled {
        return Ok(());
    }
    let earlier = coordinated_movements(before, data, airline);
    for (airport, needed) in coordinated_movements(world, data, airline) {
        if needed <= earlier.get(&airport).copied().unwrap_or(0) {
            continue;
        }
        let slots = world
            .slots
            .airport_mut(airport, data.rules.slots.capacity_weekly_movements);
        let pool = slots.pool();
        let holding = slots.holding_mut(airline);
        let short = needed.saturating_sub(holding.weekly_movements);
        if short > pool && is_strict {
            return Err(CommandError::NoSlots {
                airport,
                airport_code: data.airport(airport).iata_code.clone(),
                needed,
                held: holding.weekly_movements,
                free: pool,
            });
        }
        holding.weekly_movements += short.min(pool);
    }
    Ok(())
}

/// Queues a request for extra slots at the next season start (0 cancels).
///
/// # Errors
/// [`CommandError::NotCoordinated`] if the airport needs no slots.
pub(crate) fn request(
    world: &mut World,
    data: &GameData,
    airline: AirlineId,
    airport: AirportId,
    movements: u32,
) -> Result<(), CommandError> {
    if !is_coordinated(data, airport) || !world.slots.enabled {
        return Err(CommandError::NotCoordinated(airport));
    }
    let slots = world
        .slots
        .airport_mut(airport, data.rules.slots.capacity_weekly_movements);
    slots.holding_mut(airline).requested_movements = movements;
    prune(slots);
    Ok(())
}

/// Hands back held slots the schedule does not need to the pool.
///
/// # Errors
/// [`CommandError::NotCoordinated`] if the airport needs no slots, and
/// [`CommandError::SlotsInUse`] if the schedule needs more than would be left.
pub(crate) fn give_back(
    world: &mut World,
    data: &GameData,
    airline: AirlineId,
    airport: AirportId,
    movements: u32,
) -> Result<(), CommandError> {
    if !is_coordinated(data, airport) || !world.slots.enabled {
        return Err(CommandError::NotCoordinated(airport));
    }
    let needed = airline_movements(world, airline).get(&airport).copied().unwrap_or(0);
    let slots = world
        .slots
        .airport_mut(airport, data.rules.slots.capacity_weekly_movements);
    let holding = slots.holding_mut(airline);
    let left = holding.weekly_movements.saturating_sub(movements);
    if left < needed {
        return Err(CommandError::SlotsInUse {
            airport,
            airport_code: data.airport(airport).iata_code.clone(),
            needed,
        });
    }
    holding.weekly_movements = left;
    prune(slots);
    Ok(())
}

/// Moves every holding and request of `from` to `to` (an airline sale).
pub(crate) fn transfer(world: &mut World, from: AirlineId, to: AirlineId) {
    for slots in &mut world.slots.airports {
        let Ok(index) = slots.holdings.binary_search_by_key(&from, |h| h.airline) else {
            continue;
        };
        let old = slots.holdings.remove(index);
        let holding = slots.holding_mut(to);
        holding.weekly_movements += old.weekly_movements;
        holding.requested_movements += old.requested_movements;
        holding.used_movement_turns += old.used_movement_turns;
        holding.held_movement_turns += old.held_movement_turns;
    }
}

/// Hands every holding of a dissolved airline back to the pools.
pub(crate) fn release(world: &mut World, airline: AirlineId) {
    for slots in &mut world.slots.airports {
        slots.holdings.retain(|h| h.airline != airline);
    }
    world.slots.airports.retain(|a| !a.holdings.is_empty());
}

/// Stage 10: records this month's use of every holding and, after a
/// season's last month, applies use-it-or-lose-it and the requests.
///
/// # Arguments
/// * `date` - The month just simulated.
///
/// # Determinism
/// Airports and holdings are kept sorted by ID; no RNG.
pub(crate) fn end_month(world: &mut World, data: &GameData, date: GameDate, events: &mut Vec<TurnEvent>) {
    if !world.slots.enabled {
        return;
    }
    let needs: Vec<BTreeMap<AirportId, u32>> = world.airlines.iter().map(|a| airline_movements(world, a.id)).collect();
    for slots in &mut world.slots.airports {
        for h in &mut slots.holdings {
            let needed = needs[h.airline.index()].get(&slots.airport).copied().unwrap_or(0);
            h.used_movement_turns += needed.min(h.weekly_movements);
            h.held_movement_turns += h.weekly_movements;
        }
    }
    world.slots.season_turns += 1;
    let rules = &data.rules.slots;
    if !rules.season_start_months.contains(&date.next().month) {
        return;
    }

    // Use it or lose it.
    let turns = world.slots.season_turns.max(1);
    for slots in &mut world.slots.airports {
        for h in &mut slots.holdings {
            let used = u64::from(h.used_movement_turns);
            let held = u64::from(h.held_movement_turns);
            if held > 0 && (used as f64) < rules.use_threshold * held as f64 {
                let average = used.div_ceil(u64::from(turns)) as u32;
                let needed = needs[h.airline.index()].get(&slots.airport).copied().unwrap_or(0);
                let kept = average.max(needed).min(h.weekly_movements);
                if kept < h.weekly_movements {
                    events.push(TurnEvent::SlotsLost {
                        airline: h.airline,
                        airport: slots.airport,
                        weekly_movements: h.weekly_movements - kept,
                    });
                    h.weekly_movements = kept;
                }
            }
            h.used_movement_turns = 0;
            h.held_movement_turns = 0;
        }
    }

    // Requests for the new season.
    for slots in &mut world.slots.airports {
        let grants = allocate(slots, rules.new_entrant_max_movements, rules.new_entrant_pool_share);
        for (h, granted) in slots.holdings.iter_mut().zip(grants) {
            if h.requested_movements == 0 {
                continue;
            }
            events.push(TurnEvent::SlotsAllocated {
                airline: h.airline,
                airport: slots.airport,
                requested: h.requested_movements,
                granted,
            });
            h.weekly_movements += granted;
            h.requested_movements = 0;
        }
        prune(slots);
    }
    world.slots.airports.retain(|a| !a.holdings.is_empty());
    world.slots.season_turns = 0;
}

/// Shares an airport's pool among the requests: new entrants first, up to
/// `new_entrant_share` of the pool, then everyone.
///
/// # Returns
/// Slots granted to each holding, in holding order.
fn allocate(slots: &AirportSlots, new_entrant_max: u32, new_entrant_share: f64) -> Vec<u32> {
    let pool = slots.pool();
    let mut granted = vec![0u32; slots.holdings.len()];
    let new_entrant_budget = (f64::from(pool) * new_entrant_share).floor() as u32;
    let new_entrant_wants: Vec<u32> = slots
        .holdings
        .iter()
        .map(|h| {
            if h.weekly_movements < new_entrant_max {
                h.requested_movements
            } else {
                0
            }
        })
        .collect();
    let first = pro_rata(new_entrant_budget, &new_entrant_wants);
    for (g, f) in granted.iter_mut().zip(&first) {
        *g += f;
    }
    let left = pool - first.iter().sum::<u32>();
    let still_wants: Vec<u32> = slots
        .holdings
        .iter()
        .zip(&granted)
        .map(|(h, g)| h.requested_movements - g)
        .collect();
    for (g, s) in granted.iter_mut().zip(pro_rata(left, &still_wants)) {
        *g += s;
    }
    granted
}

/// Splits `budget` among `wants` in proportion, never giving more than
/// wanted; slots left by rounding go one each in order.
fn pro_rata(budget: u32, wants: &[u32]) -> Vec<u32> {
    let total: u64 = wants.iter().map(|&w| u64::from(w)).sum();
    if total <= u64::from(budget) {
        return wants.to_vec();
    }
    let mut shares: Vec<u32> = wants
        .iter()
        .map(|&w| (u64::from(budget) * u64::from(w) / total) as u32)
        .collect();
    let mut left = budget - shares.iter().sum::<u32>();
    while left > 0 {
        let mut gave = false;
        for (s, &w) in shares.iter_mut().zip(wants) {
            if left > 0 && *s < w {
                *s += 1;
                left -= 1;
                gave = true;
            }
        }
        if !gave {
            break;
        }
    }
    shares
}

/// Which half of the year a slot season covers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum SeasonKind {
    /// The season starting with the first of `slots.season_start_months`.
    Summer,
    /// The season starting with the second.
    Winter,
}

impl SeasonKind {
    /// The other half of the year.
    pub fn other(self) -> SeasonKind {
        match self {
            SeasonKind::Summer => SeasonKind::Winter,
            SeasonKind::Winter => SeasonKind::Summer,
        }
    }
}

/// The slot season a month falls in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SlotSeason {
    /// Summer or winter.
    pub kind: SeasonKind,
    /// The season's last month: use is judged after it.
    pub last_month: GameDate,
}

/// The season `date` falls in.
pub fn season_of(date: GameDate, data: &GameData) -> SlotSeason {
    let [summer, winter] = data.rules.slots.season_start_months;
    let kind = if (summer..winter).contains(&date.month) {
        SeasonKind::Summer
    } else {
        SeasonKind::Winter
    };
    let mut last_month = date;
    while !data.rules.slots.season_start_months.contains(&last_month.next().month) {
        last_month = last_month.next();
    }
    SlotSeason { kind, last_month }
}

/// One coordinated airport on the slot screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SlotRow {
    /// The airport.
    pub airport: AirportId,
    /// Its IATA code.
    pub code: String,
    /// Its city.
    pub city: String,
    /// Traffic rank (1 = busiest).
    pub rank: u32,
    /// Weekly movements the game's airlines can share. Unit: movements per week.
    pub capacity: u32,
    /// Free slots. Unit: weekly movements.
    pub pool: u32,
    /// Slots the viewer holds. Unit: weekly movements.
    pub held: u32,
    /// Movements the viewer's routes schedule (with queued changes). Unit: per week.
    pub needed: u32,
    /// Extra slots the viewer asked for at the next season start. Unit: weekly movements.
    pub requested: u32,
    /// Share of the held slots used so far this season, once a month was
    /// recorded. Unit: basis points.
    pub use_bp: Option<u32>,
    /// Whether the use so far is under the threshold, so slots would be lost
    /// if the season ended now.
    pub is_at_risk: bool,
    /// Whether the viewer counts as a new entrant here.
    pub is_new_entrant: bool,
}

/// Everything the slot screen shows.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SlotOverview {
    /// Whether slots apply in this game.
    pub is_enabled: bool,
    /// The current season.
    pub season: SlotSeason,
    /// Use needed to keep slots. Unit: basis points.
    pub use_threshold_bp: u32,
    /// Holding fewer slots than this at an airport makes an airline a new
    /// entrant there. Unit: weekly movements.
    pub new_entrant_max_movements: u32,
    /// Every coordinated airport: the viewer's first (held, needed or
    /// requested), then by rank.
    pub airports: Vec<SlotRow>,
}

/// The slot screen for one airline.
///
/// # Arguments
/// * `world` - Normally the session preview, so queued route changes show in `needed`.
pub fn slot_overview(world: &World, data: &GameData, viewer: AirlineId) -> SlotOverview {
    let rules = &data.rules.slots;
    let needs = airline_movements(world, viewer);
    let threshold_bp = (rules.use_threshold * 10000.0).round() as u32;
    let mut airports: Vec<SlotRow> = data
        .airports
        .iter()
        .filter(|a| is_coordinated(data, a.id))
        .map(|a| {
            let slots = world.slots.airport(a.id);
            let holding = slots.and_then(|s| s.holding(viewer));
            let held = holding.map_or(0, |h| h.weekly_movements);
            let use_bp = holding.and_then(SlotHolding::use_bp);
            SlotRow {
                airport: a.id,
                code: a.iata_code.clone(),
                city: data.airport_city[a.id.index()]
                    .map_or_else(|| a.municipality.clone(), |c| data.city(c).name.clone()),
                rank: data.airport_importance[a.id.index()].rank,
                capacity: slots.map_or(rules.capacity_weekly_movements, |s| s.capacity_weekly_movements),
                pool: slots.map_or(rules.capacity_weekly_movements, AirportSlots::pool),
                held,
                needed: needs.get(&a.id).copied().unwrap_or(0),
                requested: holding.map_or(0, |h| h.requested_movements),
                use_bp,
                is_at_risk: use_bp.is_some_and(|u| u < threshold_bp),
                is_new_entrant: held < rules.new_entrant_max_movements,
            }
        })
        .collect();
    airports.sort_by_key(|r| (r.held == 0 && r.needed == 0 && r.requested == 0, r.rank, r.airport));
    SlotOverview {
        is_enabled: world.slots.enabled,
        season: season_of(world.date, data),
        use_threshold_bp: threshold_bp,
        new_entrant_max_movements: rules.new_entrant_max_movements,
        airports,
    }
}

/// Drops holdings with nothing held, asked for or recorded.
fn prune(slots: &mut AirportSlots) {
    slots
        .holdings
        .retain(|h| h.weekly_movements > 0 || h.requested_movements > 0 || h.held_movement_turns > 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn holding(airline: u32, held: u32, requested: u32) -> SlotHolding {
        SlotHolding {
            airline: AirlineId(airline),
            weekly_movements: held,
            requested_movements: requested,
            used_movement_turns: 0,
            held_movement_turns: 0,
        }
    }

    #[test]
    fn pro_rata_never_exceeds_the_budget_or_the_wants() {
        assert_eq!(pro_rata(10, &[4, 3]), vec![4, 3]);
        assert_eq!(pro_rata(10, &[10, 10]), vec![5, 5]);
        assert_eq!(pro_rata(7, &[10, 10, 0]), vec![4, 3, 0]);
        assert_eq!(pro_rata(0, &[5]), vec![0]);
    }

    #[test]
    fn new_entrants_come_first() {
        let slots = AirportSlots {
            airport: AirportId(0),
            capacity_weekly_movements: 120,
            holdings: vec![holding(0, 80, 40), holding(1, 0, 40)],
        };
        // Pool 40: the new entrant gets half first (20), then the other
        // 20 are split between both remaining requests (40 and 20).
        let granted = allocate(&slots, 28, 0.5);
        assert_eq!(granted.iter().sum::<u32>(), 40);
        assert!(granted[1] > granted[0], "{granted:?}");
    }

    #[test]
    fn unused_requests_do_not_exceed_the_pool() {
        let slots = AirportSlots {
            airport: AirportId(0),
            capacity_weekly_movements: 100,
            holdings: vec![holding(0, 100, 30)],
        };
        assert_eq!(allocate(&slots, 28, 0.5), vec![0]);
    }
}
