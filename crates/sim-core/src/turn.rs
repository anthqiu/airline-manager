//! The monthly turn pipeline.
//!
//! [`advance_month`] runs the ten stages of the program design doc, "Turn
//! simulation engine", in a fixed order:
//!
//! 1. Commands: apply the submitted commands.
//! 2. AI decisions: commands of AI-run airlines, decided by an [`AirlineAi`]
//!    from the world at the start of the turn and last month's report.
//! 3. Environment: step the internal economy model.
//! 4. Fleet changes: deliveries, aircraft back from the hangar, C and D
//!    checks starting, lease renewals.
//! 5. Schedule expansion: departures and seats per route segment this month.
//! 6. Demand: market demand with season, economy, growth and price terms.
//! 7. Share and booking: split demand between airlines and the outside
//!    option, then between cabins, and book every market a route serves.
//! 8. Operations: delays, technical failures and cancellations along every
//!    aircraft's rotation ([`crate::operations`]).
//! 9. Finance: costs (delay and cancellation costs included), revenue,
//!    cash, service and brand scores.
//! 10. Periodic checks and report: bankruptcy, ageing, advance the calendar.
//!
//! # Markets, services and segments
//! A route with stops `[A, B, C]` serves A-B, A-C and B-C outbound and the
//! reverse pairs back. Each such pair is a *service*: it flies over one or
//! more route segments and takes its seats from all of them. In the share
//! model, all services of one airline in a market are merged into one offer
//! (frequencies add up, the rest is departure-weighted), so an airline
//! flying a market on several routes does not compete with itself; its
//! passengers are then split between the services by seat capacity.
//!
//! Seats are rationed per segment and cabin: when the services sharing a
//! segment want more seats than it has, each gets seats in proportion to its
//! demand, and the tightest segment of a service decides. Passengers who find
//! no seat in a premium cabin buy the next cabin down (all of them if the
//! cabin is not offered, `spill_down_share` otherwise).
//!
//! # Determinism
//! Each stage that draws random numbers uses its own stream from
//! [`stage_rng`]. Routes, segments, markets, airlines and aircraft are
//! always visited in ID order.

use std::collections::{BTreeMap, BTreeSet};

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::booking::{FlightInput, MonthSettlement, book_flight, sell_premium, settle_month, settle_month_expected};
use crate::cabin::{AircraftConfig, CabinClass, config_quality, fuel_burn_factor, retrofit_monthly_cents, seats};
use crate::calendar::{GameDate, departures_in_month};
use crate::command::{Applied, Charge, Command, acting_airline, apply, market_base_fare_cents, premium_fares_cents};
use crate::connections::{Link, WeeklyLeg, find_links};
use crate::demand::{SegmentDemand, current_conditions, monthly_demand, ramp_up_factor};
use crate::finance::{
    Ledger, LegActivity, leg_ledger, monthly_depreciation_cents, monthly_interest_cents, residual_value_cents,
    sales_ledger,
};
use crate::game_data::GameData;
use crate::geo::great_circle_km;
use crate::ids::{AirlineId, AirportId, MarketId, RouteId};
use crate::maintenance::{check_cost_cents, due_check, next_check, start_check};
use crate::market::{Offer, allocate, average_fare_ratio};
use crate::operations::{LegStats, simulate_month};
use crate::report::{
    AirlineReport, CommandOutcome, ConnectionReport, FareGroupReport, MarketReport, RouteReport, SegmentReport,
    TurnEvent, TurnReport,
};
use crate::revenue::{discount_share, route_demand_factor};
use crate::rng::{Stage, stage_rng};
use crate::schedule::{Direction, RotationMode, plan_airline, rotation_counts, segment_block_minutes};
use crate::slots::{self, season_of};
use crate::vp::{self, VpAction, VpRole};
use crate::world::{AircraftStatus, AirlineSale, Ownership, RouteClass, World};

/// Decides the commands of AI-run airlines (stage 2 of the turn).
///
/// The `sim-ai` crate implements it; `sim-core` only calls it, so the core
/// does not depend on any AI logic.
pub trait AirlineAi {
    /// The commands one AI airline submits this turn.
    ///
    /// # Arguments
    /// * `world` - The world at the start of the turn, before the player's
    ///   commands: AIs see the same public state the player saw.
    /// * `data` - Static game data.
    /// * `airline` - The AI airline; operating (not bankrupt).
    /// * `last_report` - Last month's report, if a month has been played.
    ///   AIs only see last month's results, as the player does.
    /// * `rng` - The stage-2 random stream, shared by all AI airlines in ID order.
    ///
    /// # Returns
    /// Commands acting for `airline`. Commands for other airlines and
    /// commands that break a rule are dropped.
    fn decide(
        &self,
        world: &World,
        data: &GameData,
        airline: AirlineId,
        last_report: Option<&TurnReport>,
        rng: &mut ChaCha8Rng,
    ) -> Vec<Command>;

    /// The commands the VPs of an airline give this turn (see [`crate::vp`]).
    ///
    /// # Arguments
    /// * `world` - The world at the start of the turn, before the player's commands.
    /// * `data` - Static game data.
    /// * `airline` - The airline; operating, with at least one VP.
    /// * `last_report` - Last month's report, if a month has been played.
    /// * `rng` - The stage-2 random stream, after every AI airline drew from it.
    ///
    /// # Returns
    /// Each command with the role of the VP that gave it. The default
    /// implementation gives none.
    fn decide_vps(
        &self,
        world: &World,
        data: &GameData,
        airline: AirlineId,
        last_report: Option<&TurnReport>,
        rng: &mut ChaCha8Rng,
    ) -> Vec<(VpRole, Command)> {
        let _ = (world, data, airline, last_report, rng);
        Vec::new()
    }
}

/// An [`AirlineAi`] that never acts: AI airlines keep what they have.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoAi;

impl AirlineAi for NoAi {
    fn decide(
        &self,
        _: &World,
        _: &GameData,
        _: AirlineId,
        _: Option<&TurnReport>,
        _: &mut ChaCha8Rng,
    ) -> Vec<Command> {
        Vec::new()
    }
}

/// The AI and what it may look at for one turn.
#[derive(Clone, Copy)]
pub struct AiTurn<'a> {
    /// Decides the AI airlines' commands.
    pub ai: &'a dyn AirlineAi,
    /// Last month's report, if any.
    pub last_report: Option<&'a TurnReport>,
}

impl AiTurn<'static> {
    /// No AI decisions this turn.
    pub const NONE: AiTurn<'static> = AiTurn {
        ai: &NoAi,
        last_report: None,
    };
}

/// Prices of the four economy fare buckets for a base fare.
fn bucket_fares(base_fare_cents: i64, data: &GameData) -> [i64; 4] {
    data.rules
        .fares
        .ladder
        .map(|multiplier| (base_fare_cents as f64 * multiplier).round() as i64)
}

/// Shares of a market's passengers wanting first, business and premium
/// economy once each class's fare level is applied: each usual share times
/// `level^-elasticity` (`[cabin] premium_fare_elasticity`), scaled down
/// together if they would leave nothing for economy. Economy takes the rest.
///
/// # Determinism
/// Uses `libm::pow`.
fn premium_shares(usual: [f64; 3], levels_bp: [u16; 3], rules: &crate::rules::Rules) -> [f64; 3] {
    let elasticity = rules.cabin.premium_fare_elasticity;
    let shares: [f64; 3] =
        std::array::from_fn(|c| usual[c] * libm::pow(f64::from(levels_bp[c]) / 10000.0, -elasticity));
    let total: f64 = shares.iter().sum();
    if total > 1.0 { shares.map(|s| s / total) } else { shares }
}

/// One configuration's flying on one route segment this month.
#[derive(Debug, Clone, Copy)]
struct ConfigFlying {
    config: AircraftConfig,
    departures: u32,
    block_minutes: u32,
}

/// Everything flown on one route segment this month.
#[derive(Debug, Clone, Default)]
struct SegmentFlying {
    /// Departures of all configurations.
    departures: u32,
    /// Seats offered this month per cabin class.
    seats: [u32; 4],
    /// Sum over configurations of departures times block minutes.
    block_departure_minutes: u64,
    /// Sum over configurations of departures times minimum turnaround.
    turnaround_departure_minutes: u64,
    /// Sum over configurations of departures times configuration quality.
    quality_departures: f64,
    /// Per configuration, in configuration order.
    flights: Vec<ConfigFlying>,
    /// Passengers on board per cabin class, filled in stage 7.
    boarded: [u32; 4],
}

impl SegmentFlying {
    fn average_block_minutes(&self) -> f64 {
        self.block_departure_minutes as f64 / f64::from(self.departures.max(1))
    }
}

/// One market a route serves in one direction.
#[derive(Debug, Clone)]
struct Service {
    /// Index into the month's routes.
    route_index: usize,
    direction: Direction,
    /// Stop indices the passengers board and leave at.
    from_stop: usize,
    to_stop: usize,
    /// Segments flown, in flying order.
    segments: Vec<usize>,
    market: MarketId,
    /// Airport-to-airport distance, for fares and the cabin demand split. Unit: km.
    market_km: u32,
    /// Departures this month: the fewest of its segments.
    departures: u32,
    /// Door-to-door time including stops. Unit: hours.
    trip_hours: f64,
    /// Extra quality of the cabins and retrofits flying it (0..1 scale).
    cabin_quality: f64,
    /// Seats of all cabins on its tightest segment, for splitting the airline's passengers.
    seat_capacity: u32,
    /// Economy base fare. Unit: cents.
    base_fare_cents: i64,
    /// Fares of first, business and premium economy. Unit: cents.
    premium_fares_cents: [i64; 3],
    /// Fare level of first, business and premium economy, which moves
    /// passengers between those cabins and economy. Unit: basis points.
    premium_fare_levels_bp: [u16; 3],
    /// Passengers won, after ramp-up.
    demand: SegmentDemand,
    /// For a connecting itinerary: the onward leg after the hub. Its first
    /// leg is `segments[0]` of `route_index`.
    connection: Option<OnwardLeg>,
}

/// The second leg of a connecting itinerary.
#[derive(Debug, Clone, Copy)]
struct OnwardLeg {
    /// Index into the month's routes.
    route_index: usize,
    /// Segment of that route.
    segment: usize,
    /// Index into the month's links.
    link: usize,
}

/// A route and what it flies this month.
#[derive(Debug, Clone)]
struct RouteFlying {
    route: RouteId,
    /// Fare factor of the configurations in this entry. A route whose
    /// configurations sell at different factors gets one entry per factor,
    /// lowest first. Unit: basis points.
    fare_factor_bp: u16,
    segments: Vec<SegmentFlying>,
}

/// Bookings of one service, filled in stage 7.
#[derive(Debug, Clone, Copy, Default)]
struct ServiceSales {
    economy: MonthSettlement,
    premium_boarded: [u32; 3],
    premium_sold: [[u32; 2]; 3],
    premium_bucket_revenue_cents: [[i64; 2]; 3],
    premium_revenue_cents: i64,
}

/// A stage of the turn pipeline, reported to progress callbacks just before
/// the stage runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum TurnStage {
    /// Stage 1: apply the submitted commands.
    Commands,
    /// Stage 2: AI decisions.
    AiDecisions,
    /// Stage 3: events and the internal economy.
    Environment,
    /// Stage 4: deliveries and lease renewals.
    FleetChanges,
    /// Stage 5: expand weekly rotations to the month.
    ScheduleExpansion,
    /// Stage 6: market demand.
    Demand,
    /// Stage 7: share allocation and booking.
    ShareAndBooking,
    /// Stage 8: operations (delays, cancellations).
    Operations,
    /// Stage 9: costs, revenue and cash.
    Finance,
    /// Stage 10: periodic checks and the report.
    Report,
}

impl TurnStage {
    /// Number of stages.
    pub const COUNT: u8 = 10;

    /// One-based position of the stage in the pipeline.
    pub fn number(self) -> u8 {
        self as u8 + 1
    }
}

/// Whether a month is simulated for real or as a quick estimate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SimMode {
    /// The real turn: demand noise and no-shows are drawn at random.
    Live,
    /// Expected values: no demand noise, expected no-shows. Used by
    /// [`crate::estimate`]; the result is never stored in a save.
    Expected,
}

/// Simulates one month and advances the world's calendar.
///
/// # Arguments
/// * `world` - The game state; updated in place.
/// * `data` - Static game data.
/// * `commands` - Commands submitted this turn, applied in order. Rejected
///   commands change nothing and are listed in the report.
///
/// # Returns
/// The month's [`TurnReport`].
///
/// # Determinism
/// Same world, data and commands give a bit-identical world and report.
pub fn advance_month(world: &mut World, data: &GameData, commands: &[Command]) -> TurnReport {
    run_month(world, data, commands, AiTurn::NONE, SimMode::Live, &mut |_| {})
}

/// [`advance_month`] with a callback that is told each stage just before it runs.
///
/// The callback cannot change the simulation; the shell uses it to show
/// progress while a turn is being settled.
///
/// # Determinism
/// Same as [`advance_month`]: the callback does not affect the result.
pub fn advance_month_with_progress(
    world: &mut World,
    data: &GameData,
    commands: &[Command],
    progress: &mut dyn FnMut(TurnStage),
) -> TurnReport {
    run_month(world, data, commands, AiTurn::NONE, SimMode::Live, progress)
}

/// [`advance_month_with_progress`] with AI airlines deciding in stage 2.
///
/// Without AI airlines in the world this gives the same result as
/// [`advance_month`].
///
/// # Determinism
/// Same as [`advance_month`], given an [`AirlineAi`] that is itself
/// deterministic and draws only from the stream it is handed.
pub fn advance_month_with_ai(
    world: &mut World,
    data: &GameData,
    commands: &[Command],
    ai: AiTurn<'_>,
    progress: &mut dyn FnMut(TurnStage),
) -> TurnReport {
    run_month(world, data, commands, ai, SimMode::Live, progress)
}

/// The turn pipeline shared by real turns and quick estimates.
pub(crate) fn run_month(
    world: &mut World,
    data: &GameData,
    commands: &[Command],
    ai: AiTurn<'_>,
    mode: SimMode,
    progress: &mut dyn FnMut(TurnStage),
) -> TurnReport {
    let rules = &data.rules;
    let date = world.date;
    let turn = date.turn_index();
    let days = date.days();
    let mut events = Vec::new();
    let airline_count = world.airlines.len();
    let mut ledgers = vec![Ledger::default(); airline_count];

    // Stage 1: commands.
    progress(TurnStage::Commands);
    let cash_before: Vec<i64> = world.airlines.iter().map(|a| a.cash_cents).collect();
    // Capital cash flows for the report. Deposits and sale proceeds move cash
    // when the command is applied; balances due on delivery move it in stage 9.
    let mut purchases = vec![0i64; airline_count];
    let mut sales = vec![0i64; airline_count];
    let mut balances_due = vec![0i64; airline_count];
    let mut outcomes = Vec::with_capacity(commands.len());
    // AIs decide on the world as it was at the start of the turn.
    let (ai_commands, vp_commands) = decide_ai(world, data, ai, commands);
    for command in commands {
        match apply(world, data, command) {
            Ok(applied) => {
                book_charges(&applied, &mut ledgers, &mut purchases, &mut sales);
                note_sale(command, &mut events);
                outcomes.push(CommandOutcome::Applied { applied });
            }
            Err(error) => outcomes.push(CommandOutcome::Rejected { error }),
        }
    }

    // Stage 2: AI decisions. A command an earlier one made invalid is dropped.
    progress(TurnStage::AiDecisions);
    for command in &ai_commands {
        if let Ok(applied) = apply(world, data, command) {
            book_charges(&applied, &mut ledgers, &mut purchases, &mut sales);
            note_sale(command, &mut events);
        }
    }
    // VPs act after the AIs; their commands on what the player changed this
    // turn were dropped in `decide_ai`.
    let mut vp_actions = Vec::new();
    for (airline, role, command) in vp_commands {
        if let Ok(applied) = apply(world, data, &command) {
            book_charges(&applied, &mut ledgers, &mut purchases, &mut sales);
            vp_actions.push(VpAction { airline, role, command });
        }
    }
    // Borrow, Repay, aircraft deposits and aircraft sales move cash during
    // stages 1 and 2; the borrowing part is what remains after the capital
    // flows. Modification charges are paid in stage 9 with the other costs.
    let net_borrowing: Vec<i64> = world
        .airlines
        .iter()
        .zip(&cash_before)
        .enumerate()
        .map(|(a, (airline, before))| airline.cash_cents - before + purchases[a] - sales[a])
        .collect();

    // Stage 3: environment.
    progress(TurnStage::Environment);
    let mut environment_rng = stage_rng(world.seed, date.year, date.month, Stage::Environment);
    let volatility = world.settings.volatility;
    world
        .economy
        .step(turn, volatility, &rules.economy, &mut environment_rng);
    let mut events_rng = stage_rng(world.seed, date.year, date.month, Stage::Events);
    for event in crate::events::step_events(world, data, &mut events_rng) {
        events.push(TurnEvent::EventStarted { event });
    }

    // Stage 4: fleet changes.
    progress(TurnStage::FleetChanges);
    let bankrupt: Vec<bool> = world.airlines.iter().map(|a| a.bankrupt).collect();
    for aircraft in &mut world.aircraft {
        match aircraft.status {
            // A bankrupt airline takes no deliveries; a buyer would.
            AircraftStatus::OnOrder {
                delivery_turn,
                balance_due_cents,
            } if delivery_turn <= turn && !bankrupt[aircraft.airline.index()] => {
                aircraft.status = AircraftStatus::Active;
                events.push(TurnEvent::AircraftDelivered { aircraft: aircraft.id });
                if balance_due_cents > 0 {
                    purchases[aircraft.airline.index()] += balance_due_cents;
                    balances_due[aircraft.airline.index()] += balance_due_cents;
                    events.push(TurnEvent::PurchaseBalancePaid {
                        aircraft: aircraft.id,
                        cents: balance_due_cents,
                    });
                }
            }
            AircraftStatus::Modification { return_turn } if return_turn <= turn => {
                aircraft.status = AircraftStatus::Active;
                events.push(TurnEvent::ModificationDone { aircraft: aircraft.id });
            }
            AircraftStatus::Maintenance { check, return_turn } if return_turn <= turn => {
                aircraft.status = AircraftStatus::Active;
                events.push(TurnEvent::CheckDone {
                    aircraft: aircraft.id,
                    check,
                });
            }
            AircraftStatus::Stored {
                return_turn: Some(return_turn),
                ..
            } if return_turn <= turn => {
                aircraft.status = AircraftStatus::Active;
                events.push(TurnEvent::AircraftReactivated { aircraft: aircraft.id });
            }
            // Check clocks stop while parked: the next checks move a month later.
            AircraftStatus::Stored { .. } => {
                aircraft.next_c_check_turn += 1;
                aircraft.next_d_check_turn += 1;
            }
            _ => {}
        }
        if aircraft.status == AircraftStatus::Active && !bankrupt[aircraft.airline.index()] {
            if let Some(check) = due_check(aircraft, turn) {
                let return_turn = start_check(aircraft, check, turn, &rules.maintenance);
                let cost = check_cost_cents(data.aircraft_type(aircraft.aircraft_type), check, &rules.maintenance);
                ledgers[aircraft.airline.index()].checks_cents += cost;
                events.push(TurnEvent::CheckStarted {
                    aircraft: aircraft.id,
                    check,
                    until: GameDate::from_turn_index(return_turn),
                    cents: cost,
                });
            } else {
                let (check, start) = next_check(aircraft);
                if start == turn + rules.maintenance.warning_turns {
                    events.push(TurnEvent::CheckAnnounced {
                        aircraft: aircraft.id,
                        check,
                        starts: GameDate::from_turn_index(start),
                    });
                }
            }
        }
        if aircraft.is_in_fleet()
            && let Ownership::DryLease { lease_end_turn, .. } = &mut aircraft.ownership
            && *lease_end_turn < turn
        {
            *lease_end_turn = turn + rules.fleet.dry_lease_min_term_turns - 1;
            events.push(TurnEvent::LeaseExtended {
                aircraft: aircraft.id,
                lease_end_turn: *lease_end_turn,
            });
        }
    }

    // Stage 5: schedule expansion. Automatic aircraft get this month's
    // rotations; every available aircraft's weekly legs repeat over the month.
    progress(TurnStage::ScheduleExpansion);
    for airline in 0..airline_count {
        if world.airlines[airline].bankrupt {
            continue;
        }
        let plan = plan_airline(world, data, AirlineId(airline as u32));
        for (aircraft, rotation) in plan.rotations {
            world.aircraft[aircraft.index()].rotation = rotation;
        }
        for (route, round_trips) in plan.unscheduled {
            events.push(TurnEvent::TripsNotScheduled { route, round_trips });
        }
    }
    let mut weekly: BTreeMap<(RouteId, u8, AircraftConfig), u32> = BTreeMap::new();
    for aircraft in &mut world.aircraft {
        if world.airlines[aircraft.airline.index()].bankrupt || !aircraft.is_available_at(turn) {
            if aircraft.rotation_mode == RotationMode::Auto {
                aircraft.rotation.clear();
            }
            continue;
        }
        let config = aircraft.config();
        for ((route, segment), count) in rotation_counts(&aircraft.rotation) {
            *weekly.entry((route, segment, config)).or_default() += count;
        }
    }
    let mut flying: Vec<RouteFlying> = Vec::new();
    for route in world.routes.iter().filter(|r| r.is_open) {
        if world.airlines[route.airline.index()].bankrupt {
            continue;
        }
        let factor_of = |config: &AircraftConfig| {
            route
                .assignments
                .iter()
                .find(|a| a.config == *config)
                .map_or(10000, |a| a.fare_factor_bp())
        };
        let mut factors: Vec<u16> = weekly
            .keys()
            .filter(|(r, _, _)| *r == route.id)
            .map(|(_, _, config)| factor_of(config))
            .collect();
        factors.sort_unstable();
        factors.dedup();
        if factors.is_empty() {
            factors.push(10000);
        }
        for fare_factor_bp in factors {
            let mut segments = vec![SegmentFlying::default(); route.segment_count()];
            for (s, segment) in segments.iter_mut().enumerate() {
                for (&(r, seg, config), &per_week) in &weekly {
                    if r != route.id || usize::from(seg) != s || factor_of(&config) != fare_factor_bp {
                        continue;
                    }
                    let aircraft_type = data.aircraft_type(config.aircraft_type);
                    let departures = departures_in_month(per_week, days);
                    let block = segment_block_minutes(route, s, aircraft_type, data);
                    let per_departure = seats(aircraft_type, &config.cabin);
                    segment.departures += departures;
                    for (offered, per) in segment.seats.iter_mut().zip(per_departure) {
                        *offered += per * departures;
                    }
                    segment.block_departure_minutes += u64::from(departures) * u64::from(block);
                    segment.turnaround_departure_minutes +=
                        u64::from(departures) * u64::from(aircraft_type.min_turnaround_minutes);
                    segment.quality_departures += f64::from(departures) * config_quality(&config, rules);
                    segment.flights.push(ConfigFlying {
                        config,
                        departures,
                        block_minutes: block,
                    });
                }
            }
            flying.push(RouteFlying {
                route: route.id,
                fare_factor_bp,
                segments,
            });
        }
    }

    // The markets every route serves, with this month's departures.
    let weeks = f64::from(days) / 7.0;
    let mut services: Vec<Service> = Vec::new();
    for (route_index, rf) in flying.iter().enumerate() {
        let route = &world.routes[rf.route.index()];
        let n = route.stops.len();
        for direction in [Direction::Out, Direction::Back] {
            // Stop indices in flying order.
            let order: Vec<usize> = match direction {
                Direction::Out => (0..n).collect(),
                Direction::Back => (0..n).rev().collect(),
            };
            for p in 0..n {
                for q in p + 1..n {
                    let (from_stop, to_stop) = (order[p], order[q]);
                    let Some(market) = data.market_id(route.stop_cities[from_stop], route.stop_cities[to_stop]) else {
                        continue;
                    };
                    let segments: Vec<usize> = (p..q).map(|k| route.segment_from(order[k], direction)).collect();
                    let departures = segments.iter().map(|&s| rf.segments[s].departures).min().unwrap_or(0);
                    let mut minutes = 0.0;
                    let mut quality = 0.0;
                    for (k, &s) in segments.iter().enumerate() {
                        let seg = &rf.segments[s];
                        minutes += seg.average_block_minutes();
                        quality += seg.quality_departures / f64::from(seg.departures.max(1));
                        if k > 0 {
                            minutes += seg.turnaround_departure_minutes as f64 / f64::from(seg.departures.max(1));
                        }
                    }
                    let seat_capacity = segments
                        .iter()
                        .map(|&s| rf.segments[s].seats.iter().sum::<u32>())
                        .min()
                        .unwrap_or(0);
                    let market_km = great_circle_km(
                        data.airport(route.stops[from_stop]).position,
                        data.airport(route.stops[to_stop]).position,
                    )
                    .round() as u32;
                    services.push(Service {
                        route_index,
                        direction,
                        from_stop,
                        to_stop,
                        segments,
                        market,
                        market_km,
                        departures,
                        trip_hours: minutes / 60.0,
                        cabin_quality: quality / (q - p) as f64,
                        seat_capacity,
                        base_fare_cents: scale_fare(
                            market_base_fare_cents(market_km, route.fare_levels_bp[CabinClass::Economy.index()], data),
                            rf.fare_factor_bp,
                        ),
                        premium_fares_cents: premium_fares_cents(market_km, &route.fare_levels_bp, data)
                            .map(|f| scale_fare(f, rf.fare_factor_bp)),
                        premium_fare_levels_bp: [
                            route.fare_levels_bp[0],
                            route.fare_levels_bp[1],
                            route.fare_levels_bp[2],
                        ],
                        demand: SegmentDemand::default(),
                        connection: None,
                    });
                }
            }
        }
    }
    let links = connecting_services(world, data, turn, days, &flying, &mut services);

    // Stage 6: demand, for every market at least one service flies.
    progress(TurnStage::Demand);
    let mut by_market: BTreeMap<MarketId, BTreeMap<AirlineId, Vec<usize>>> = BTreeMap::new();
    for (index, service) in services.iter().enumerate() {
        if service.departures > 0 {
            let airline = world.routes[flying[service.route_index].route.index()].airline;
            by_market
                .entry(service.market)
                .or_default()
                .entry(airline)
                .or_default()
                .push(index);
        }
    }
    let conditions = current_conditions(world, data);
    let share_effects = crate::property::ShareEffects::of(world);
    let mut demand_rng = stage_rng(world.seed, date.year, date.month, Stage::Demand);
    let sigma = rules.demand.noise_sigma;
    let mut market_demand: BTreeMap<MarketId, SegmentDemand> = BTreeMap::new();
    for (&market_id, airlines) in &by_market {
        let market = data.market(market_id);
        let (origin, destination) = (data.city(market.origin), data.city(market.destination));
        let reference = market.reference_fare_cents as f64;
        // How each airline's passengers would split between its services.
        let splits: Vec<Vec<SegmentDemand>> = airlines
            .values()
            .map(|indices| service_shares(indices, &services, reference, data))
            .collect();
        // One offer per airline: its services merged, weighted by departures;
        // where they differ in fare or trip time, each segment sees the fare
        // that gives the utility of the services it would choose.
        let offers: Vec<Offer> = airlines
            .iter()
            .zip(&splits)
            .map(|((&airline, indices), split)| {
                let mut offer = Offer {
                    weekly_frequency: 0.0,
                    quality: 0.0,
                    fare_ratio: SegmentDemand::default(),
                    trip_hours: 0.0,
                    awareness: share_effects.awareness(airline, market.origin),
                    lounge: 0.0,
                };
                let mut departures = 0.0;
                for &i in indices {
                    let s = &services[i];
                    let w = f64::from(s.departures);
                    let fares = bucket_fares(s.base_fare_cents, data);
                    departures += w;
                    let preset_quality = |route_index: usize| {
                        let route = &world.routes[flying[route_index].route.index()];
                        world.airlines[airline.index()].route_quality(
                            world.airlines[airline.index()]
                                .service_effect(route.service_preset, &rules.service)
                                .score,
                        )
                    };
                    let quality = match s.connection {
                        Some(onward) => (preset_quality(s.route_index) + preset_quality(onward.route_index)) / 2.0,
                        None => preset_quality(s.route_index),
                    };
                    offer.quality += w * (quality + s.cabin_quality);
                    offer.fare_ratio.business += w * fares[rules.share.business.perceived_bucket] as f64 / reference;
                    offer.fare_ratio.leisure += w * fares[rules.share.leisure.perceived_bucket] as f64 / reference;
                    offer.trip_hours += w * s.trip_hours;
                    let origin = world.routes[flying[s.route_index].route.index()].stops[s.from_stop];
                    offer.lounge += w * match s.connection {
                        Some(onward) => {
                            0.5 * (share_effects.lounge(airline, origin)
                                + share_effects.lounge(airline, links[onward.link].hub))
                        }
                        None => share_effects.lounge(airline, origin),
                    };
                }
                let trip_hours = offer.trip_hours / departures;
                let mut fare_ratio = offer.fare_ratio.scaled(1.0 / departures);
                if indices.len() > 1 {
                    let chosen = |c: &crate::rules::SegmentShareRules, share: &dyn Fn(&SegmentDemand) -> f64| {
                        let (mut ratio, mut hours) = (0.0, 0.0);
                        for (&i, sh) in indices.iter().zip(split) {
                            let s = &services[i];
                            ratio += share(sh) * bucket_fares(s.base_fare_cents, data)[c.perceived_bucket] as f64
                                / reference;
                            hours += share(sh) * s.trip_hours;
                        }
                        if c.price > 0.0 {
                            ratio + c.time_per_hour / c.price * (hours - trip_hours)
                        } else {
                            ratio
                        }
                    };
                    fare_ratio = SegmentDemand {
                        business: chosen(&rules.share.business, &|sh| sh.business),
                        leisure: chosen(&rules.share.leisure, &|sh| sh.leisure),
                    };
                }
                Offer {
                    weekly_frequency: departures / weeks,
                    quality: offer.quality / departures,
                    fare_ratio,
                    trip_hours,
                    awareness: offer.awareness,
                    lounge: offer.lounge / departures,
                }
            })
            .collect();
        let outside_ratio = SegmentDemand {
            business: rules.outside_option.business_fare_ratio,
            leisure: rules.outside_option.leisure_fare_ratio,
        };
        let estimate = monthly_demand(market, origin, destination, outside_ratio, &conditions, rules);
        let fare_ratio = average_fare_ratio(&offers, estimate.total(), rules);
        let noise = match mode {
            SimMode::Live => libm::exp(sigma * crate::rng::standard_normal(&mut demand_rng) - 0.5 * sigma * sigma),
            SimMode::Expected => 1.0,
        };
        let demand = monthly_demand(market, origin, destination, fare_ratio, &conditions, rules).scaled(noise);
        market_demand.insert(market_id, demand);

        // Stage 7 (first part): share allocation, then the airline's
        // passengers are split between its services by seat capacity.
        let first = &services[airlines.values().next().map_or(0, |v| v[0])];
        let direct_hours =
            f64::from(first.market_km) / rules.outside_option.cruise_kmh + f64::from(rules.ops.taxi_minutes) / 60.0;
        let allocation = allocate(demand, &offers, direct_hours, rules);
        for ((indices, won), shares) in airlines.values().zip(allocation.per_offer).zip(&splits) {
            for (&i, share) in indices.iter().zip(shares) {
                let ramp_of = |route_index: usize| {
                    let route = &world.routes[flying[route_index].route.index()];
                    if route.established {
                        1.0
                    } else {
                        ramp_up_factor(route.months_operated, rules)
                    }
                };
                let ramp = match services[i].connection {
                    Some(onward) => ramp_of(services[i].route_index).min(ramp_of(onward.route_index)),
                    None => ramp_of(services[i].route_index),
                };
                services[i].demand = SegmentDemand {
                    business: won.business * share.business,
                    leisure: won.leisure * share.leisure,
                }
                .scaled(ramp);
            }
        }
    }

    // Stage 7 (second part): cabins and booking, route by route.
    progress(TurnStage::ShareAndBooking);
    let mut booking_rng = stage_rng(world.seed, date.year, date.month, Stage::Booking);
    let mut service_sales = vec![ServiceSales::default(); services.len()];
    let mut by_route: Vec<Vec<usize>> = vec![Vec::new(); flying.len()];
    for (i, s) in services.iter().enumerate() {
        if s.connection.is_none() {
            by_route[s.route_index].push(i);
        }
    }
    let spill_share = rules.cabin.spill_down_share;
    // Each route's demand factor and the discount seat share it sells this month.
    let demand_factors: Vec<f64> = flying
        .iter()
        .map(|rf| route_demand_factor(world, data, &world.routes[rf.route.index()].stops))
        .collect();
    let discount_shares: Vec<f64> = flying
        .iter()
        .zip(&demand_factors)
        .map(|(rf, &factor)| {
            let route = &world.routes[rf.route.index()];
            discount_share(route.discount_mode, route.protection_bp, factor, &rules.booking)
        })
        .collect();
    for (route_index, indices) in by_route.iter().enumerate() {
        let route = &world.routes[flying[route_index].route.index()];
        let share = discount_shares[route_index];
        let segments = &mut flying[route_index].segments;
        // Demand per service and cabin, business and leisure apart.
        let mut want: Vec<[SegmentDemand; 4]> = indices.iter().map(|&i| cabin_demand(&services[i], rules)).collect();
        // Premium cabins, most expensive first; what does not fit spills down.
        for c in 0..3 {
            let offered: Vec<bool> = indices
                .iter()
                .map(|&i| services[i].segments.iter().all(|&s| segments[s].seats[c] > 0))
                .collect();
            let factors = segment_factors(segments, indices, &services, &want, &offered, c);
            let seats = service_seats(segments, indices, &services, &want, c);
            for (k, &i) in indices.iter().enumerate() {
                let wanted = want[k][c];
                let accepted = if offered[k] {
                    let f = services[i].segments.iter().map(|&s| factors[s]).fold(1.0, f64::min);
                    wanted.scaled(f)
                } else {
                    SegmentDemand::default()
                };
                let sales = sell_premium(
                    accepted,
                    seats[k],
                    share,
                    services[i].premium_fares_cents[c],
                    c != CabinClass::First.index(),
                    &rules.booking,
                );
                let boarded = sales.sold[0] + sales.sold[1];
                let rate = if offered[k] { spill_share } else { 1.0 };
                let spill = SegmentDemand {
                    business: (wanted.business - accepted.business) * rate,
                    leisure: (wanted.leisure - accepted.leisure + sales.spilled_leisure) * rate,
                };
                want[k][c + 1].business += spill.business;
                want[k][c + 1].leisure += spill.leisure;
                service_sales[i].premium_boarded[c] = boarded;
                service_sales[i].premium_sold[c] = sales.sold;
                service_sales[i].premium_bucket_revenue_cents[c] = sales.revenue_cents;
                service_sales[i].premium_revenue_cents += sales.revenue_cents.iter().sum::<i64>();
                for &s in &services[i].segments {
                    segments[s].boarded[c] += boarded;
                }
            }
        }
        // Economy: each service books against its share of the seats.
        let y = CabinClass::Economy.index();
        let economy_seats = service_seats(segments, indices, &services, &want, y);
        for (k, &i) in indices.iter().enumerate() {
            let s = &services[i];
            let wanted = want[k][y];
            let virtual_seats = economy_seats[k];
            let departures = s.departures;
            let per_flight_seats = if departures > 0 {
                (virtual_seats / f64::from(departures)).floor() as u32
            } else {
                0
            };
            let per_flight = if departures > 0 {
                wanted.scaled(1.0 / f64::from(departures))
            } else {
                SegmentDemand::default()
            };
            let flight = book_flight(
                &FlightInput {
                    seats: f64::from(per_flight_seats),
                    overbooking: f64::from(route.overbooking_bp) / 10000.0,
                    protection: 1.0 - share,
                    business_demand: per_flight.business,
                    leisure_demand: per_flight.leisure,
                },
                &rules.booking,
            );
            let fares = bucket_fares(s.base_fare_cents, data);
            let settlement = match mode {
                SimMode::Live => settle_month(
                    &flight,
                    departures,
                    per_flight_seats,
                    &fares,
                    &rules.booking,
                    &mut booking_rng,
                ),
                SimMode::Expected => {
                    settle_month_expected(&flight, departures, per_flight_seats, &fares, &rules.booking)
                }
            };
            for &seg in &s.segments {
                segments[seg].boarded[y] += settlement.boarded;
            }
            service_sales[i].economy = settlement;
        }
    }

    book_connections(
        &services,
        &mut service_sales,
        &mut flying,
        &discount_shares,
        data,
        mode,
        &mut booking_rng,
    );

    // Stage 8: operations.
    progress(TurnStage::Operations);
    let mut operations_rng = stage_rng(world.seed, date.year, date.month, Stage::Operations);
    let disruptions = crate::events::Disruptions::of(world, data);
    let operations = simulate_month(world, data, days, &disruptions, &mut operations_rng);

    // Stage 9: finance.
    progress(TurnStage::Finance);
    let fuel_index = world.economy.fuel_index;
    let mut segment_departures: BTreeMap<(RouteId, usize), u32> = BTreeMap::new();
    for rf in &flying {
        for (s, segment) in rf.segments.iter().enumerate() {
            *segment_departures.entry((rf.route, s)).or_default() += segment.departures;
        }
    }
    let mut route_ledgers: Vec<Ledger> = vec![Ledger::default(); flying.len()];
    let mut route_block_minutes: Vec<u64> = vec![0; flying.len()];
    let mut stats = vec![AirlineStats::default(); airline_count];
    for (route_index, rf) in flying.iter().enumerate() {
        let route = &world.routes[rf.route.index()];
        let a = route.airline.index();
        let preset = &world.airlines[a].service_effect(route.service_preset, &rules.service);
        for (s, segment) in rf.segments.iter().enumerate() {
            let km = route.segment_km(s);
            // Passengers on board are split between configurations by seats;
            // the last configuration takes what rounding leaves.
            let mut left = segment.boarded;
            for (f, flight) in segment.flights.iter().enumerate() {
                let aircraft_type = data.aircraft_type(flight.config.aircraft_type);
                let per_departure = seats(aircraft_type, &flight.config.cabin);
                let boarded: [u32; 4] = if f + 1 == segment.flights.len() {
                    left
                } else {
                    std::array::from_fn(|c| {
                        let offered = segment.seats[c];
                        let mine = per_departure[c] * flight.departures;
                        let share = (u64::from(segment.boarded[c]) * u64::from(mine))
                            .checked_div(u64::from(offered))
                            .unwrap_or(0) as u32;
                        share.min(left[c])
                    })
                };
                for c in 0..4 {
                    left[c] -= boarded[c];
                }
                let ledger = leg_ledger(
                    &LegActivity {
                        departures: flight.departures,
                        block_minutes: flight.block_minutes,
                        distance_km: km,
                        aircraft_type,
                        fuel_burn_factor: fuel_burn_factor(flight.config.retrofits, rules),
                        seats: per_departure,
                        boarded,
                    },
                    fuel_index,
                    preset,
                    rules,
                );
                route_ledgers[route_index].add(&ledger);
                ledgers[a].add(&ledger);
                let block = u64::from(flight.departures) * u64::from(flight.block_minutes);
                route_block_minutes[route_index] += block;
                stats[a].block_minutes += block;
            }
            let seats_total: u32 = segment.seats.iter().sum();
            let boarded_total: u32 = segment.boarded.iter().sum();
            if let Some(ops) = operations.segments.get(&(route.id, s as u8)) {
                let mut ledger = disruption_ledger(ops, segment.departures, seats_total, boarded_total, rules);
                let all = segment_departures.get(&(route.id, s)).copied().unwrap_or(0);
                if all > segment.departures {
                    ledger.disruption_cents = (u128::try_from(ledger.disruption_cents.max(0)).unwrap_or(0)
                        * u128::from(segment.departures)
                        / u128::from(all)) as i64;
                }
                route_ledgers[route_index].add(&ledger);
                ledgers[a].add(&ledger);
            }
            stats[a].departures += segment.departures;
            stats[a].seat_km += u64::from(seats_total) * u64::from(km);
            stats[a].passenger_km += u64::from(boarded_total) * u64::from(km);
        }
        for &i in &by_route[route_index] {
            let sold = &service_sales[i];
            let ledger = sales_ledger(
                sold.economy.ticket_revenue_cents + sold.premium_revenue_cents,
                sold.economy.denied,
                rules,
            );
            route_ledgers[route_index].add(&ledger);
            ledgers[a].add(&ledger);
            let boarded = sold.economy.boarded + sold.premium_boarded.iter().sum::<u32>();
            stats[a].passengers += boarded;
            stats[a].preset_score_passengers += u64::from(preset.score) * u64::from(boarded);
            stats[a].denied += sold.economy.denied;
        }
    }

    // Connecting itineraries: revenue split between the two routes by distance.
    let mut route_connecting = vec![0u32; flying.len()];
    let mut connections = Vec::new();
    for (i, s) in services.iter().enumerate() {
        let Some(onward) = s.connection else {
            continue;
        };
        let sold = &service_sales[i];
        let boarded = sold.economy.boarded + sold.premium_boarded.iter().sum::<u32>();
        let revenue = sold.economy.ticket_revenue_cents + sold.premium_revenue_cents;
        let first = &world.routes[flying[s.route_index].route.index()];
        let second = &world.routes[flying[onward.route_index].route.index()];
        let (km1, km2) = (
            i64::from(first.segment_km(s.segments[0])),
            i64::from(second.segment_km(onward.segment)),
        );
        let revenue1 = (revenue * km1).checked_div(km1 + km2).unwrap_or(revenue);
        let a = first.airline.index();
        for (route_index, ledger) in [
            (s.route_index, sales_ledger(revenue1, sold.economy.denied, rules)),
            (onward.route_index, sales_ledger(revenue - revenue1, 0, rules)),
        ] {
            route_ledgers[route_index].add(&ledger);
            ledgers[a].add(&ledger);
            route_connecting[route_index] += boarded;
        }
        let preset = world.airlines[a].service_effect(first.service_preset, &rules.service);
        stats[a].passengers += boarded;
        stats[a].connecting_passengers += boarded;
        stats[a].preset_score_passengers += u64::from(preset.score) * u64::from(boarded);
        stats[a].denied += sold.economy.denied;
        let link: &Link = &links[onward.link];
        if boarded > 0 {
            connections.push(ConnectionReport {
                airline: first.airline,
                origin: link.origin,
                hub: link.hub,
                destination: link.destination,
                first_route: first.id,
                second_route: second.id,
                market: s.market,
                weekly_connections: link.weekly_connections,
                average_wait_minutes: link.average_wait_minutes.round() as u32,
                demand: s.demand.total().round() as u32,
                passengers: boarded,
                revenue_cents: revenue,
            });
        }
    }

    // Airport property and naming rights: each airline's passengers per
    // airport (departing at the origin, and again at a connecting hub).
    let mut traffic: Vec<BTreeMap<AirportId, crate::property::AirportTraffic>> = vec![BTreeMap::new(); airline_count];
    for (i, s) in services.iter().enumerate() {
        let sold = &service_sales[i];
        let premium = sold.premium_boarded[0] + sold.premium_boarded[1];
        let boarded = sold.economy.boarded + sold.premium_boarded.iter().sum::<u32>();
        if boarded == 0 {
            continue;
        }
        let route = &world.routes[flying[s.route_index].route.index()];
        let mut at = |airport: AirportId| {
            let t = traffic[route.airline.index()].entry(airport).or_default();
            t.departing += boarded;
            t.premium += premium;
        };
        at(route.stops[s.from_stop]);
        if let Some(onward) = s.connection {
            at(links[onward.link].hub);
        }
    }
    let airport_passengers: Vec<crate::property::AirportPassengers> = traffic
        .iter()
        .enumerate()
        .flat_map(|(a, by_airport)| {
            by_airport
                .iter()
                .map(move |(&airport, t)| crate::property::AirportPassengers {
                    airline: AirlineId(a as u32),
                    airport,
                    departing: t.departing,
                    premium: t.premium,
                })
        })
        .collect();
    let (property_ledgers, property_reports) = crate::property::settle_month(world, data, &conditions, &traffic, days);
    for (ledger, extra) in ledgers.iter_mut().zip(&property_ledgers) {
        ledger.add(extra);
    }

    // Airline-level costs: aircraft ownership, retrofit fees, overhead and interest.
    let mut fixed = vec![Ledger::default(); airline_count];
    let mut families: Vec<Vec<&str>> = vec![Vec::new(); airline_count];
    for aircraft in &mut world.aircraft {
        if !aircraft.is_in_fleet() || world.airlines[aircraft.airline.index()].bankrupt {
            continue;
        }
        let a = aircraft.airline.index();
        let aircraft_type = data.aircraft_type(aircraft.aircraft_type);
        stats[a].active_aircraft += 1;
        if matches!(aircraft.status, AircraftStatus::Stored { .. }) {
            fixed[a].storage_cents += rules.fleet.storage_monthly_cents;
        } else {
            fixed[a].overhead_cents += rules.costs.overhead_cents_per_aircraft;
            fixed[a].service_cents += retrofit_monthly_cents(aircraft.retrofits, rules);
        }
        if !families[a].contains(&aircraft_type.family.as_str()) {
            families[a].push(aircraft_type.family.as_str());
        }
        match &mut aircraft.ownership {
            Ownership::DryLease {
                rent_cents_per_month, ..
            } => fixed[a].aircraft_rent_cents += *rent_cents_per_month,
            Ownership::Owned { book_value_cents } => {
                let floor = residual_value_cents(aircraft_type, rules);
                let depreciation =
                    monthly_depreciation_cents(aircraft_type, rules).min((*book_value_cents - floor).max(0));
                *book_value_cents -= depreciation;
                fixed[a].depreciation_cents += depreciation;
            }
        }
    }
    for (a, airline) in world.airlines.iter().enumerate() {
        if airline.bankrupt {
            continue;
        }
        fixed[a].overhead_cents += rules.costs.overhead_cents_per_month
            + rules.costs.overhead_cents_per_family * families[a].len() as i64
            + rules.hubs.monthly_cost_cents * airline.hubs.len() as i64;
        fixed[a].interest_cents += monthly_interest_cents(airline.debt_cents, rules);
        let revenue = ledgers[a].revenue();
        ledgers[a].management_cents += airline
            .vps
            .iter()
            .map(|vp| rules.vp.monthly_pay_cents(vp, stats[a].active_aircraft, revenue))
            .sum::<i64>();
        ledgers[a].add(&fixed[a]);
    }

    // Each route carries its block-time share of its airline's fixed costs (for reporting only).
    for (route_index, ledger) in route_ledgers.iter_mut().enumerate() {
        let a = world.routes[flying[route_index].route.index()].airline.index();
        let total = stats[a].block_minutes;
        if total == 0 {
            continue;
        }
        let share = route_block_minutes[route_index] as f64 / total as f64;
        let part = |cents: i64| (cents as f64 * share).round() as i64;
        ledger.aircraft_rent_cents += part(fixed[a].aircraft_rent_cents);
        ledger.depreciation_cents += part(fixed[a].depreciation_cents);
        ledger.overhead_cents += part(fixed[a].overhead_cents);
        ledger.service_cents += part(fixed[a].service_cents);
    }

    // Cash, service score and brand.
    let window = rules.service_score.brand_window_months;
    let fleet_age_years = average_fleet_age_years(world);
    for (a, airline) in world.airlines.iter_mut().enumerate() {
        if airline.bankrupt {
            continue;
        }
        airline.cash_cents += ledgers[a].cash_flow() - balances_due[a];
        let s = &stats[a];
        // The passenger-weighted preset score of the routes flown; with no
        // passengers the last score's preset part carries over.
        let preset_score = if s.passengers > 0 {
            s.preset_score_passengers as f64 / f64::from(s.passengers)
        } else {
            f64::from(airline.service_score) + f64::from(airline.service_penalty)
        };
        let denied_percent = if s.passengers + s.denied > 0 {
            f64::from(s.denied) * 100.0 / f64::from(s.passengers + s.denied)
        } else {
            0.0
        };
        let denied_penalty = denied_percent * f64::from(rules.service_score.denied_boarding_penalty_per_percent);
        let age_over = (fleet_age_years[a] - f64::from(rules.service_score.age_penalty_from_years)).max(0.0);
        let age_penalty = age_over * f64::from(rules.service_score.age_penalty_per_year);
        let ops = &operations.airlines[a];
        let (late_penalty, cancellation_penalty) = if ops.scheduled() > 0 {
            let rules = &rules.service_score;
            let on_time_percent = f64::from(ops.own_on_time_bp()) / 100.0;
            (
                (rules.on_time_target_percent - on_time_percent).max(0.0) * f64::from(rules.late_penalty_per_percent),
                f64::from(ops.own_cancelled_bp()) / 100.0 * f64::from(rules.cancellation_penalty_per_percent),
            )
        } else {
            (0.0, 0.0)
        };
        let penalty = (denied_penalty + age_penalty + late_penalty + cancellation_penalty)
            .round()
            .clamp(0.0, 1000.0);
        let score = (preset_score - penalty).round().clamp(0.0, 1000.0) as u16;
        airline.service_penalty = penalty as u16;
        airline.service_score = score;
        airline.service_history.push(score);
        if airline.service_history.len() > window {
            let excess = airline.service_history.len() - window;
            airline.service_history.drain(..excess);
        }
        let sum: u32 = airline.service_history.iter().map(|&v| u32::from(v)).sum();
        let count = airline.service_history.len() as u32;
        airline.brand_score = ((sum + count / 2) / count.max(1)) as u16;
    }

    // Stage 10: periodic checks, ageing, report.
    progress(TurnStage::Report);
    let mut newly_bankrupt = Vec::new();
    for airline in world.airlines.iter_mut().filter(|a| !a.bankrupt) {
        if airline.cash_cents < 0 {
            airline.negative_cash_turns = airline.negative_cash_turns.saturating_add(1);
            events.push(TurnEvent::NegativeCash {
                airline: airline.id,
                months: airline.negative_cash_turns,
            });
            if world.settings.bankruptcy_enabled
                && airline.negative_cash_turns >= rules.finance.bankruptcy_after_negative_turns
            {
                airline.bankrupt = true;
                events.push(TurnEvent::Bankrupt { airline: airline.id });
                newly_bankrupt.push(airline.id);
            }
        } else {
            airline.negative_cash_turns = 0;
        }
    }
    for &airline in &newly_bankrupt {
        crate::property::release(world, airline);
    }
    crate::property::step_month(world, data, &mut events);
    list_failed_airlines(world, data, &newly_bankrupt, &mut events);
    dissolve_unsold_airlines(world, turn, &mut events);
    slots::end_month(world, data, date, &mut events);
    apply_seasonal_schedules(world, data, &mut events);
    for route in world.routes.iter_mut().filter(|r| r.is_open) {
        if world.airlines[route.airline.index()].bankrupt {
            route.is_open = false;
        } else {
            route.months_operated += 1;
        }
    }
    for aircraft in world.aircraft.iter_mut().filter(|a| a.is_in_fleet()) {
        aircraft.age_months += 1;
    }

    let airlines = world
        .airlines
        .iter()
        .enumerate()
        .map(|(a, airline)| {
            let s = &stats[a];
            AirlineReport {
                airline: airline.id,
                ledger: ledgers[a],
                net_borrowing_cents: net_borrowing[a],
                aircraft_purchases_cents: purchases[a],
                aircraft_sales_cents: sales[a],
                cash_cents: airline.cash_cents,
                debt_cents: airline.debt_cents,
                passengers: s.passengers,
                connecting_passengers: s.connecting_passengers,
                departures: s.departures,
                block_minutes: s.block_minutes,
                seat_km: s.seat_km,
                passenger_km: s.passenger_km,
                load_factor_bp: (s.passenger_km * 10000).checked_div(s.seat_km).unwrap_or(0) as u32,
                denied_boardings: s.denied,
                active_aircraft: s.active_aircraft,
                utilization_minutes_per_day: s
                    .block_minutes
                    .checked_div(u64::from(s.active_aircraft) * u64::from(days))
                    .unwrap_or(0) as u32,
                service_score: airline.service_score,
                brand_score: airline.brand_score,
                flights_scheduled: operations.airlines[a].scheduled(),
                flights_on_time: operations.airlines[a].on_time,
                flights_cancelled: operations.airlines[a].cancelled,
                flights_cancelled_by_events: operations.airlines[a].event_cancelled,
                technical_failures: operations.airlines[a].technical_failures,
                spare_swaps: operations.airlines[a].spare_swaps,
            }
        })
        .collect();

    let entry_reports: Vec<RouteReport> = flying
        .iter()
        .enumerate()
        .map(|(route_index, rf)| {
            let route = &world.routes[rf.route.index()];
            let mut ops = LegStats::default();
            for s in 0..route.segment_count() {
                if let Some(stats) = operations.segments.get(&(route.id, s as u8)) {
                    ops.add(stats);
                }
            }
            RouteReport {
                route: route.id,
                airline: route.airline,
                stops: route.stops.clone(),
                segments: rf
                    .segments
                    .iter()
                    .enumerate()
                    .map(|(s, seg)| SegmentReport {
                        segment: s as u8,
                        distance_km: route.segment_km(s),
                        departures: seg.departures,
                        seats: seg.seats,
                        boarded: seg.boarded,
                    })
                    .collect(),
                markets: by_route[route_index]
                    .iter()
                    .map(|&i| {
                        let s = &services[i];
                        let sold = &service_sales[i];
                        MarketReport {
                            direction: s.direction,
                            from_stop: s.from_stop as u8,
                            to_stop: s.to_stop as u8,
                            market: s.market,
                            distance_km: s.market_km,
                            market_demand: market_demand.get(&s.market).map_or(0, |d| d.total().round() as u32),
                            route_demand: s.demand.total().round() as u32,
                            departures: s.departures,
                            economy: sold.economy,
                            premium_boarded: sold.premium_boarded,
                            premium_sold: sold.premium_sold,
                            premium_bucket_revenue_cents: sold.premium_bucket_revenue_cents,
                            premium_revenue_cents: sold.premium_revenue_cents,
                        }
                    })
                    .collect(),
                ledger: route_ledgers[route_index],
                flights_scheduled: ops.scheduled(),
                flights_on_time: ops.on_time,
                flights_cancelled: ops.cancelled,
                connecting_passengers: route_connecting[route_index],
                demand_factor: demand_factors[route_index],
                discount_share_bp: (discount_shares[route_index] * 10000.0).round() as u16,
                fare_groups: Vec::new(),
            }
        })
        .collect();
    let routes = merge_fare_groups(&flying, entry_reports);

    world.date = date.next();
    crate::used_market::forget_replaced(world, data);
    TurnReport {
        date,
        business_index: world.economy.business_index,
        fuel_index,
        region_indices: world.economy.regions.iter().map(|r| r.index).collect(),
        airlines,
        routes,
        commands: outcomes,
        events,
        connections,
        vp_actions,
        properties: property_reports,
        airport_passengers,
    }
}

/// A fare scaled by a fare factor. Unit: cents.
fn scale_fare(cents: i64, factor_bp: u16) -> i64 {
    if factor_bp == 10000 {
        cents
    } else {
        (cents as f64 * f64::from(factor_bp) / 10000.0).round() as i64
    }
}

/// How an airline's passengers in a market split between its services, per
/// segment: by seats, weighted by how each segment values the service's
/// fare and trip time (the share model's price and time terms). Services
/// that differ only in seats split by seats, as before; a faster, dearer
/// service (Concorde) wins more business than leisure passengers.
///
/// # Determinism
/// Uses `libm::exp`; utilities are shifted by their maximum.
fn service_shares(
    indices: &[usize],
    services: &[Service],
    reference_cents: f64,
    data: &GameData,
) -> Vec<SegmentDemand> {
    let rules = &data.rules;
    let split = |coefficients: &crate::rules::SegmentShareRules| -> Vec<f64> {
        let options: Vec<(f64, f64, f64)> = indices
            .iter()
            .map(|&i| {
                let s = &services[i];
                let fare = bucket_fares(s.base_fare_cents, data)[coefficients.perceived_bucket] as f64;
                (
                    f64::from(s.seat_capacity),
                    fare / reference_cents.max(1.0),
                    s.trip_hours,
                )
            })
            .collect();
        preference_split(&options, coefficients)
    };
    let business = split(&rules.share.business);
    let leisure = split(&rules.share.leisure);
    business
        .into_iter()
        .zip(leisure)
        .map(|(business, leisure)| SegmentDemand { business, leisure })
        .collect()
}

/// Shares of one segment's passengers between an airline's services, each
/// given as (seats, fare ratio, trip hours): seats times
/// `exp(-price * fare ratio - time * hours)`, normalised. Equal seats are
/// used when no service has any.
fn preference_split(options: &[(f64, f64, f64)], coefficients: &crate::rules::SegmentShareRules) -> Vec<f64> {
    let utilities: Vec<f64> = options
        .iter()
        .map(|&(_, fare_ratio, hours)| -coefficients.price * fare_ratio - coefficients.time_per_hour * hours)
        .collect();
    let top = utilities.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let weights: Vec<f64> = options
        .iter()
        .zip(&utilities)
        .map(|(&(seats, _, _), &u)| seats * libm::exp(u - top))
        .collect();
    let total: f64 = weights.iter().sum();
    if total > 0.0 {
        weights.iter().map(|w| w / total).collect()
    } else {
        vec![1.0 / options.len() as f64; options.len()]
    }
}

/// Merges the reports of a route's fare groups into one report per route,
/// listing what each group sold when there are several.
fn merge_fare_groups(flying: &[RouteFlying], entries: Vec<RouteReport>) -> Vec<RouteReport> {
    let group = |rf: &RouteFlying, report: &RouteReport| FareGroupReport {
        fare_factor_bp: rf.fare_factor_bp,
        departures: report.segments.first().map_or(0, |s| s.departures),
        seats: report.segments.iter().map(|s| s.seats.iter().sum::<u32>()).sum(),
        boarded: report.segments.iter().map(|s| s.boarded.iter().sum::<u32>()).sum(),
        ticket_revenue_cents: report.markets.iter().map(MarketReport::ticket_revenue_cents).sum(),
    };
    let mut routes: Vec<RouteReport> = Vec::with_capacity(entries.len());
    for (rf, report) in flying.iter().zip(entries) {
        match routes.last_mut() {
            Some(last) if last.route == report.route => {
                if last.fare_groups.is_empty() {
                    let first = flying.iter().find(|f| f.route == report.route).map(|f| (f, &*last));
                    if let Some((f, r)) = first {
                        let g = group(f, r);
                        last.fare_groups.push(g);
                    }
                }
                last.fare_groups.push(group(rf, &report));
                last.merge_group(&report);
            }
            _ => routes.push(report),
        }
    }
    routes
}

/// Seats of cabin `class` each service of a route may fill this month: on
/// each of its segments, the segment's seats split between the services that
/// fly it in proportion to what they want; the tightest segment counts.
fn service_seats(
    segments: &[SegmentFlying],
    indices: &[usize],
    services: &[Service],
    want: &[[SegmentDemand; 4]],
    class: usize,
) -> Vec<f64> {
    indices
        .iter()
        .enumerate()
        .map(|(k, &i)| {
            let wanted = want[k][class].total();
            let mut seats = f64::INFINITY;
            for &seg in &services[i].segments {
                let total: f64 = indices
                    .iter()
                    .enumerate()
                    .filter(|(_, j)| services[**j].segments.contains(&seg))
                    .map(|(m, _)| want[m][class].total())
                    .sum();
                let cap = f64::from(segments[seg].seats[class]);
                let part = if total > 0.0 { cap * wanted / total } else { cap };
                seats = seats.min(part);
            }
            seats
        })
        .collect()
}

/// Splits a service's passengers between the cabin classes (first,
/// business, premium economy, economy), business and leisure apart.
fn cabin_demand(s: &Service, rules: &crate::rules::Rules) -> [SegmentDemand; 4] {
    let class = RouteClass::of(s.market_km, &rules.service.route_class);
    let (business, leisure) = rules.cabin.premium_demand(class);
    let business = premium_shares(business, s.premium_fare_levels_bp, rules);
    let leisure = premium_shares(leisure, s.premium_fare_levels_bp, rules);
    let mut split = [SegmentDemand::default(); 4];
    for c in 0..3 {
        split[c] = SegmentDemand {
            business: s.demand.business * business[c],
            leisure: s.demand.leisure * leisure[c],
        };
    }
    split[3] = SegmentDemand {
        business: s.demand.business * (1.0 - business.iter().sum::<f64>()),
        leisure: s.demand.leisure * (1.0 - leisure.iter().sum::<f64>()),
    };
    split
}

/// Stage 5: finds each airline's connections at its hubs (see
/// [`crate::connections`]) and adds one service per link to `services`,
/// for markets the airline does not fly direct.
///
/// # Returns
/// The links; each connecting service points at its link.
fn connecting_services(
    world: &World,
    data: &GameData,
    turn: u32,
    days: u32,
    flying: &[RouteFlying],
    services: &mut Vec<Service>,
) -> Vec<Link> {
    let rules = &data.rules;
    let route_index_of: BTreeMap<(RouteId, u16), usize> = flying
        .iter()
        .enumerate()
        .map(|(i, rf)| ((rf.route, rf.fare_factor_bp), i))
        .collect();
    let airline_of = |route_index: usize| world.routes[flying[route_index].route.index()].airline;
    let direct: BTreeSet<(AirlineId, MarketId)> = services
        .iter()
        .filter(|s| s.departures > 0)
        .map(|s| (airline_of(s.route_index), s.market))
        .collect();
    let mut weekly_legs: BTreeMap<AirlineId, Vec<WeeklyLeg>> = BTreeMap::new();
    for aircraft in &world.aircraft {
        if world.airlines[aircraft.airline.index()].bankrupt || !aircraft.is_available_at(turn) {
            continue;
        }
        let aircraft_type = data.aircraft_type(aircraft.aircraft_type);
        let config = aircraft.config();
        for leg in &aircraft.rotation {
            let route = &world.routes[leg.route.index()];
            let factor = route
                .assignments
                .iter()
                .find(|a| a.config == config)
                .map_or(10000, |a| a.fare_factor_bp());
            let Some(&route_index) = route_index_of.get(&(leg.route, factor)) else {
                continue;
            };
            let segment = usize::from(leg.segment);
            let (from, to) = route.segment_airports(segment);
            weekly_legs.entry(aircraft.airline).or_default().push(WeeklyLeg {
                route_index,
                segment,
                from,
                to,
                km: route.segment_km(segment),
                departure_minute: leg.departure_minute,
                block_minutes: segment_block_minutes(route, segment, aircraft_type, data).min(u32::from(u16::MAX))
                    as u16,
            });
        }
    }
    let market_of = |origin: AirportId, destination: AirportId| {
        let (o, d) = (
            data.airport_city[origin.index()]?,
            data.airport_city[destination.index()]?,
        );
        if o == d { None } else { data.market_id(o, d) }
    };
    let airport_km = |a: AirportId, b: AirportId| great_circle_km(data.airport(a).position, data.airport(b).position);
    let mut links = Vec::new();
    for (&airline, legs) in &weekly_legs {
        let a = &world.airlines[airline.index()];
        let found = find_links(
            legs,
            |hub| a.is_hub(hub),
            |origin, _, destination, flown_km| {
                market_of(origin, destination).is_some_and(|m| !direct.contains(&(airline, m)))
                    && f64::from(flown_km) <= rules.hubs.max_circuity * airport_km(origin, destination)
            },
            &rules.hubs,
        );
        links.extend(found);
    }
    for (index, link) in links.iter().enumerate() {
        let ((r1, s1), (r2, s2)) = (link.first, link.second);
        let (seg1, seg2) = (&flying[r1].segments[s1], &flying[r2].segments[s2]);
        let departures = departures_in_month(link.weekly_connections, days)
            .min(seg1.departures)
            .min(seg2.departures);
        let Some(market) = market_of(link.origin, link.destination) else {
            continue;
        };
        if departures == 0 {
            continue;
        }
        let first = &world.routes[flying[r1].route.index()];
        let second = &world.routes[flying[r2].route.index()];
        let levels: [u16; 4] = std::array::from_fn(|c| {
            ((u32::from(first.fare_levels_bp[c]) + u32::from(second.fare_levels_bp[c])) / 2) as u16
        });
        let factor_bp = ((u32::from(flying[r1].fare_factor_bp) + u32::from(flying[r2].fare_factor_bp)) / 2) as u16;
        let market_km = airport_km(link.origin, link.destination).round() as u32;
        let quality = |seg: &SegmentFlying| seg.quality_departures / f64::from(seg.departures.max(1));
        let seats = |seg: &SegmentFlying| seg.seats.iter().sum::<u32>();
        services.push(Service {
            route_index: r1,
            direction: Direction::Out,
            from_stop: 0,
            to_stop: 0,
            segments: vec![s1],
            market,
            market_km,
            departures,
            trip_hours: (seg1.average_block_minutes() + link.average_wait_minutes + seg2.average_block_minutes())
                / 60.0,
            cabin_quality: (quality(seg1) + quality(seg2)) / 2.0,
            seat_capacity: seats(seg1).min(seats(seg2)),
            base_fare_cents: scale_fare(
                market_base_fare_cents(market_km, levels[CabinClass::Economy.index()], data),
                factor_bp,
            ),
            premium_fares_cents: premium_fares_cents(market_km, &levels, data).map(|f| scale_fare(f, factor_bp)),
            premium_fare_levels_bp: [levels[0], levels[1], levels[2]],
            demand: SegmentDemand::default(),
            connection: Some(OnwardLeg {
                route_index: r2,
                segment: s2,
                link: index,
            }),
        });
    }
    links
}

/// Stage 7 (last part): connecting passengers take the seats direct
/// passengers left on both legs, itinerary by itinerary in service order;
/// no overbooking.
fn book_connections(
    services: &[Service],
    sales: &mut [ServiceSales],
    flying: &mut [RouteFlying],
    discount_shares: &[f64],
    data: &GameData,
    mode: SimMode,
    rng: &mut ChaCha8Rng,
) {
    let rules = &data.rules;
    for (i, s) in services.iter().enumerate() {
        let Some(onward) = s.connection else {
            continue;
        };
        let legs = [(s.route_index, s.segments[0]), (onward.route_index, onward.segment)];
        let free = |flying: &[RouteFlying], class: usize| {
            legs.iter()
                .map(|&(r, g)| {
                    let seg = &flying[r].segments[g];
                    seg.seats[class].saturating_sub(seg.boarded[class])
                })
                .min()
                .unwrap_or(0)
        };
        let offered =
            |flying: &[RouteFlying], class: usize| legs.iter().all(|&(r, g)| flying[r].segments[g].seats[class] > 0);
        let share = discount_shares[s.route_index];
        let mut want = cabin_demand(s, rules);
        for c in 0..3 {
            let wanted = want[c];
            let is_offered = offered(flying, c);
            let room = free(flying, c);
            let fits = if is_offered {
                (wanted.total().floor() as u32).min(room)
            } else {
                0
            };
            let taken = if wanted.total() > 0.0 {
                f64::from(fits) / wanted.total()
            } else {
                0.0
            };
            let sold = sell_premium(
                wanted.scaled(taken),
                f64::from(room),
                share,
                s.premium_fares_cents[c],
                c != CabinClass::First.index(),
                &rules.booking,
            );
            let boarded = sold.sold[0] + sold.sold[1];
            let rate = if is_offered { rules.cabin.spill_down_share } else { 1.0 };
            want[c + 1].business += wanted.business * (1.0 - taken) * rate;
            want[c + 1].leisure += (wanted.leisure * (1.0 - taken) + sold.spilled_leisure) * rate;
            sales[i].premium_boarded[c] = boarded;
            sales[i].premium_sold[c] = sold.sold;
            sales[i].premium_bucket_revenue_cents[c] = sold.revenue_cents;
            sales[i].premium_revenue_cents += sold.revenue_cents.iter().sum::<i64>();
            for &(r, g) in &legs {
                flying[r].segments[g].boarded[c] += boarded;
            }
        }
        let y = CabinClass::Economy.index();
        let per_flight_seats = free(flying, y).checked_div(s.departures).unwrap_or(0);
        let per_flight = want[y].scaled(1.0 / f64::from(s.departures.max(1)));
        let flight = book_flight(
            &FlightInput {
                seats: f64::from(per_flight_seats),
                overbooking: 0.0,
                protection: 1.0 - share,
                business_demand: per_flight.business,
                leisure_demand: per_flight.leisure,
            },
            &rules.booking,
        );
        let fares = bucket_fares(s.base_fare_cents, data);
        let settlement = match mode {
            SimMode::Live => settle_month(&flight, s.departures, per_flight_seats, &fares, &rules.booking, rng),
            SimMode::Expected => settle_month_expected(&flight, s.departures, per_flight_seats, &fares, &rules.booking),
        };
        for &(r, g) in &legs {
            flying[r].segments[g].boarded[y] += settlement.boarded;
        }
        sales[i].economy = settlement;
    }
}

/// Delay costs and cancellation compensation of one route segment.
///
/// Delay minutes are charged per installed seat of an average departure;
/// each cancelled leg compensates an average departure's passengers.
/// Computes the AI airlines' commands for this turn, in airline ID order,
/// then the VPs' commands of the other airlines, in airline ID order.
///
/// A VP command that touches what the player changed this turn
/// ([`vp::conflicts_with_player`]) is dropped.
#[allow(clippy::type_complexity)]
fn decide_ai(
    world: &World,
    data: &GameData,
    ai: AiTurn<'_>,
    player_commands: &[Command],
) -> (Vec<Command>, Vec<(AirlineId, VpRole, Command)>) {
    let date = world.date;
    let mut rng = stage_rng(world.seed, date.year, date.month, Stage::AiDecisions);
    let mut commands = Vec::new();
    for airline in world.airlines.iter().filter(|a| a.is_ai() && !a.bankrupt) {
        let decided = ai.ai.decide(world, data, airline.id, ai.last_report, &mut rng);
        commands.extend(
            decided
                .into_iter()
                .filter(|c| acting_airline(world, c).is_none_or(|a| a == airline.id)),
        );
    }
    let mut vp_commands = Vec::new();
    for airline in world
        .airlines
        .iter()
        .filter(|a| !a.is_ai() && !a.bankrupt && !a.vps.is_empty())
    {
        let decided = ai.ai.decide_vps(world, data, airline.id, ai.last_report, &mut rng);
        vp_commands.extend(
            decided
                .into_iter()
                .filter(|(_, c)| acting_airline(world, c).is_none_or(|a| a == airline.id))
                .filter(|(_, c)| !vp::conflicts_with_player(c, player_commands))
                .map(|(role, c)| (airline.id, role, c)),
        );
    }
    (commands, vp_commands)
}

/// Reports a successful [`Command::BuyAirline`].
fn note_sale(command: &Command, events: &mut Vec<TurnEvent>) {
    if let Command::BuyAirline { airline, target } = command {
        events.push(TurnEvent::AirlineSold {
            airline: *target,
            buyer: *airline,
        });
    }
}

/// Books a command's charges: costs into the ledgers, capital payments into
/// the purchase and sale totals.
fn book_charges(applied: &Applied, ledgers: &mut [Ledger], purchases: &mut [i64], sales: &mut [i64]) {
    for charge in &applied.charges {
        match *charge {
            Charge::RouteLaunch { airline, cents } => ledgers[airline.index()].marketing_cents += cents,
            Charge::LeaseReturnPenalty { airline, cents } => ledgers[airline.index()].lease_penalty_cents += cents,
            Charge::AircraftDeposit { airline, cents } | Charge::AirlineAcquisition { airline, cents } => {
                purchases[airline.index()] += cents
            }
            Charge::AircraftSale {
                airline,
                proceeds_cents,
                loss_cents,
            } => {
                sales[airline.index()] += proceeds_cents;
                ledgers[airline.index()].aircraft_sale_loss_cents += loss_cents;
            }
            Charge::AircraftModification { airline, cents } => ledgers[airline.index()].modification_cents += cents,
            Charge::AircraftStorage { airline, cents } => ledgers[airline.index()].storage_cents += cents,
            Charge::PropertyBuilt { airline, cents } => purchases[airline.index()] += cents,
            Charge::PropertySale {
                airline,
                proceeds_cents,
                loss_cents,
            } => {
                sales[airline.index()] += proceeds_cents;
                ledgers[airline.index()].property_sale_loss_cents += loss_cents;
            }
            Charge::NamingRightsEnded { airline, cents } => ledgers[airline.index()].sponsorship_cents += cents,
        }
    }
}

/// The asking price of a failed airline: a share of its owned aircraft's
/// book value, less the debt and overdraft the buyer assumes, at least the
/// rules' minimum. Unit: cents.
pub fn sale_price_cents(world: &World, data: &GameData, airline: AirlineId) -> i64 {
    let f = &data.rules.finance;
    let book: i64 = world
        .aircraft
        .iter()
        .filter(|a| a.airline == airline && a.status != AircraftStatus::Gone)
        .map(|a| match a.ownership {
            Ownership::Owned { book_value_cents } => book_value_cents,
            Ownership::DryLease { .. } => 0,
        })
        .sum();
    let Some(a) = world.airline(airline) else {
        return f.sale_min_price_cents;
    };
    let assumed = a.debt_cents + (-a.cash_cents).max(0);
    let value = (book as f64 * f.sale_price_share_of_owned_book).round() as i64 - assumed;
    value.max(f.sale_min_price_cents)
}

/// Lists AI airlines that failed this turn for sale, with the routes they
/// flew. The player's airline is never listed: its failure ends the game.
fn list_failed_airlines(world: &mut World, data: &GameData, failed: &[AirlineId], events: &mut Vec<TurnEvent>) {
    let turn = world.date.turn_index();
    for &id in failed {
        if !world.airlines[id.index()].is_ai() {
            continue;
        }
        let price_cents = sale_price_cents(world, data, id);
        let until_turn = turn + data.rules.finance.sale_listing_turns;
        let routes = world.open_routes(id).map(|r| r.id).collect();
        world.airlines[id.index()].sale = Some(AirlineSale {
            price_cents,
            until_turn,
            routes,
        });
        events.push(TurnEvent::AirlineListed {
            airline: id,
            price_cents,
            until: GameDate::from_turn_index(until_turn),
        });
    }
}

/// Dissolves airlines whose sale listing ran out: their aircraft leave the
/// game (leases end, owned aircraft and orders go back to the market).
fn dissolve_unsold_airlines(world: &mut World, turn: u32, events: &mut Vec<TurnEvent>) {
    for airline in world.airlines.iter_mut() {
        if airline.sale.as_ref().is_some_and(|s| s.until_turn <= turn) {
            airline.sale = None;
            airline.dissolved = true;
            events.push(TurnEvent::AirlineDissolved { airline: airline.id });
        }
    }
    let gone: Vec<AirlineId> = world.airlines.iter().filter(|a| a.dissolved).map(|a| a.id).collect();
    for airline in gone {
        slots::release(world, airline);
    }
    let dissolved: Vec<bool> = world.airlines.iter().map(|a| a.dissolved).collect();
    for aircraft in world.aircraft.iter_mut().filter(|a| dissolved[a.airline.index()]) {
        aircraft.status = AircraftStatus::Gone;
        aircraft.rotation.clear();
    }
}

fn disruption_ledger(ops: &LegStats, departures: u32, seats: u32, boarded: u32, rules: &crate::rules::Rules) -> Ledger {
    let o = &rules.operations;
    let per_departure = |total: u32| -> f64 { f64::from(total) / f64::from(departures.max(1)) };
    let delay = ops.excess_delay_minutes as f64 * per_departure(seats) * o.delay_cents_per_seat_minute as f64;
    let own = f64::from(ops.cancelled - ops.event_cancelled) * o.cancellation_cents_per_passenger as f64;
    let by_events = f64::from(ops.event_cancelled) * rules.events.cancellation_cents_per_passenger as f64;
    let cancellations = (own + by_events) * per_departure(boarded);
    Ledger {
        disruption_cents: (delay + cancellations).round() as i64,
        ..Ledger::default()
    }
}

/// For one cabin, the share of the wanted seats each segment can give:
/// `min(1, seats / wanted)` over the services that offer the cabin.
fn segment_factors(
    segments: &[SegmentFlying],
    indices: &[usize],
    services: &[Service],
    want: &[[SegmentDemand; 4]],
    offered: &[bool],
    class: usize,
) -> Vec<f64> {
    let mut wanted = vec![0.0; segments.len()];
    for (k, &i) in indices.iter().enumerate() {
        if offered[k] {
            for &s in &services[i].segments {
                wanted[s] += want[k][class].total();
            }
        }
    }
    segments
        .iter()
        .zip(wanted)
        .map(|(seg, w)| {
            if w > 0.0 {
                (f64::from(seg.seats[class]) / w).min(1.0)
            } else {
                1.0
            }
        })
        .collect()
}

/// Per-airline counters collected during stages 7 and 9.
#[derive(Debug, Clone, Copy, Default)]
struct AirlineStats {
    passengers: u32,
    connecting_passengers: u32,
    /// Sum over legs of the route preset score times boarded passengers.
    preset_score_passengers: u64,
    denied: u32,
    departures: u32,
    block_minutes: u64,
    seat_km: u64,
    passenger_km: u64,
    active_aircraft: u32,
}

/// Sets every seasonal schedule to the current slot season's frequency, and
/// reports each airline whose routes changed when a season begins.
fn apply_seasonal_schedules(world: &mut World, data: &GameData, events: &mut Vec<TurnEvent>) {
    let season = season_of(world.date, data).kind;
    let mut changed = vec![0u32; world.airlines.len()];
    for route in world.routes.iter_mut().filter(|r| r.is_open) {
        let mut route_changed = false;
        for a in &mut route.assignments {
            if let Some(s) = a.seasonal {
                let trips = s.in_season(season);
                route_changed |= a.weekly_round_trips != trips;
                a.weekly_round_trips = trips;
            }
        }
        if route_changed {
            changed[route.airline.index()] += 1;
        }
    }
    for (a, &routes) in changed.iter().enumerate() {
        if routes > 0 {
            events.push(TurnEvent::SeasonalSchedulesApplied {
                airline: AirlineId(a as u32),
                season,
                routes,
            });
        }
    }
}

/// Average age of each airline's active fleet, in years (0 for an empty fleet).
fn average_fleet_age_years(world: &World) -> Vec<f64> {
    let mut totals = vec![(0u64, 0u64); world.airlines.len()];
    for aircraft in world.aircraft.iter().filter(|a| a.is_in_fleet()) {
        let t = &mut totals[aircraft.airline.index()];
        t.0 += u64::from(aircraft.age_months);
        t.1 += 1;
    }
    totals
        .iter()
        .map(|&(months, count)| {
            if count == 0 {
                0.0
            } else {
                months as f64 / count as f64 / 12.0
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const RULES_TOML: &str = include_str!("../../../data/rules.toml");

    #[test]
    fn premium_shares_follow_each_class_fare_level() {
        let rules = crate::rules::Rules::from_toml(RULES_TOML).unwrap_or_else(|e| panic!("{e}"));
        let usual = [0.05, 0.30, 0.10];
        assert_eq!(premium_shares(usual, [10000; 3], &rules), usual);
        let dear = premium_shares(usual, [10000, 13000, 7000], &rules);
        assert_eq!(dear[0], usual[0]);
        assert!(dear[1] < usual[1], "dearer business loses passengers");
        assert!(dear[2] > usual[2], "cheaper premium economy wins passengers");
        // Shares never leave less than nothing for economy.
        let crowded = premium_shares([0.4, 0.4, 0.4], [7000; 3], &rules);
        assert!(crowded.iter().sum::<f64>() <= 1.0 + 1e-12);
    }

    #[test]
    fn business_pays_more_than_leisure_for_a_faster_flight() {
        let rules = crate::rules::Rules::from_toml(RULES_TOML).unwrap_or_else(|e| panic!("{e}"));
        // Equal seats: a subsonic flight at the route's fares, and Concorde
        // at twice the fare, four hours faster.
        let same = [(100.0, 1.0, 8.0), (100.0, 1.0, 8.0)];
        assert_eq!(preference_split(&same, &rules.share.business), vec![0.5, 0.5]);
        let options = [(100.0, 1.0, 8.0), (100.0, 2.0, 4.0)];
        let business = preference_split(&options, &rules.share.business)[1];
        let leisure = preference_split(&options, &rules.share.leisure)[1];
        assert!(business > 0.5, "business takes Concorde at twice the fare: {business}");
        assert!(leisure < 0.2, "leisure mostly flies subsonic: {leisure}");
        assert_eq!(
            preference_split(&[(0.0, 1.0, 1.0), (0.0, 2.0, 1.0)], &rules.share.leisure),
            vec![0.5, 0.5]
        );
    }
}
