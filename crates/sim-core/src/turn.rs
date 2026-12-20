//! The monthly turn pipeline.
//!
//! [`advance_month`] runs the ten stages of the program design doc, "Turn
//! simulation engine", in a fixed order:
//!
//! 1. Commands: apply the submitted commands.
//! 2. AI decisions: not in M1 (one player airline, no AI).
//! 3. Environment: step the internal economy model.
//! 4. Fleet changes: deliveries and lease renewals.
//! 5. Schedule expansion: departures per route direction this month.
//! 6. Demand: market demand with season, economy, growth and price terms.
//! 7. Share and booking: split demand between airlines and the outside
//!    option, then book a representative flight per route direction.
//! 8. Operations: not in M1 (no delays or cancellations yet).
//! 9. Finance: costs, revenue, cash, service and brand scores.
//! 10. Periodic checks and report: bankruptcy, ageing, advance the calendar.
//!
//! # Determinism
//! Each stage that draws random numbers uses its own stream from
//! [`stage_rng`]. Routes, markets, airlines and aircraft are always visited in
//! ID order.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::booking::{FlightInput, book_flight, settle_month, settle_month_expected};
use crate::calendar::departures_in_month;
use crate::command::{Charge, Command, apply};
use crate::demand::{DemandConditions, SegmentDemand, growth_factor, monthly_demand, ramp_up_factor};
use crate::finance::{
    Ledger, LegActivity, leg_ledger, monthly_depreciation_cents, monthly_interest_cents, residual_value_cents,
};
use crate::game_data::GameData;
use crate::ids::{AirlineId, MarketId, RouteId};
use crate::market::{Offer, allocate, average_fare_ratio};
use crate::report::{AirlineReport, CommandOutcome, DirectionReport, RouteReport, TurnEvent, TurnReport};
use crate::rng::{Stage, stage_rng};
use crate::schedule::{Direction, RotationMode, plan_airline, rotation_counts, route_block_minutes};
use crate::world::{AircraftStatus, Ownership, World};

/// What stage 5 decided for one route direction.
#[derive(Debug, Clone, Copy)]
struct Leg {
    route: RouteId,
    market: MarketId,
    departures: u32,
    block_minutes: u32,
    seats: u32,
}

/// Prices of the four fare buckets for a base fare.
fn bucket_fares(base_fare_cents: i64, data: &GameData) -> [i64; 4] {
    data.rules
        .fares
        .ladder
        .map(|multiplier| (base_fare_cents as f64 * multiplier).round() as i64)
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
    run_month(world, data, commands, SimMode::Live, &mut |_| {})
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
    run_month(world, data, commands, SimMode::Live, progress)
}

/// The turn pipeline shared by real turns and quick estimates.
pub(crate) fn run_month(
    world: &mut World,
    data: &GameData,
    commands: &[Command],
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
    for command in commands {
        match apply(world, data, command) {
            Ok(applied) => {
                for charge in &applied.charges {
                    match *charge {
                        Charge::RouteLaunch { airline, cents } => ledgers[airline.index()].marketing_cents += cents,
                        Charge::LeaseReturnPenalty { airline, cents } => {
                            ledgers[airline.index()].lease_penalty_cents += cents
                        }
                        Charge::AircraftDeposit { airline, cents } => purchases[airline.index()] += cents,
                        Charge::AircraftSale {
                            airline,
                            proceeds_cents,
                            loss_cents,
                        } => {
                            sales[airline.index()] += proceeds_cents;
                            ledgers[airline.index()].aircraft_sale_loss_cents += loss_cents;
                        }
                    }
                }
                outcomes.push(CommandOutcome::Applied { applied });
            }
            Err(error) => outcomes.push(CommandOutcome::Rejected { error }),
        }
    }
    // Borrow, Repay, aircraft deposits and aircraft sales move cash during
    // stage 1; the borrowing part is what remains after the capital flows.
    let net_borrowing: Vec<i64> = world
        .airlines
        .iter()
        .zip(&cash_before)
        .enumerate()
        .map(|(a, (airline, before))| airline.cash_cents - before + purchases[a] - sales[a])
        .collect();

    // Stage 2: AI decisions (none yet).
    progress(TurnStage::AiDecisions);

    // Stage 3: environment.
    progress(TurnStage::Environment);
    let mut environment_rng = stage_rng(world.seed, date.year, date.month, Stage::Environment);
    let volatility = world.settings.volatility;
    world
        .economy
        .step(turn, volatility, &rules.economy, &mut environment_rng);

    // Stage 4: fleet changes.
    progress(TurnStage::FleetChanges);
    for aircraft in &mut world.aircraft {
        if let AircraftStatus::OnOrder {
            delivery_turn,
            balance_due_cents,
        } = aircraft.status
            && delivery_turn <= turn
        {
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
        if aircraft.status == AircraftStatus::Active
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
    let mut weekly: BTreeMap<(RouteId, Direction), u32> = BTreeMap::new();
    for aircraft in &mut world.aircraft {
        if world.airlines[aircraft.airline.index()].bankrupt || !aircraft.is_available_at(turn) {
            if aircraft.rotation_mode == RotationMode::Auto {
                aircraft.rotation.clear();
            }
            continue;
        }
        for (key, count) in rotation_counts(&aircraft.rotation) {
            *weekly.entry(key).or_default() += count;
        }
    }
    let mut legs: Vec<Leg> = Vec::new();
    for route in world.routes.iter().filter(|r| r.is_open) {
        if world.airlines[route.airline.index()].bankrupt {
            continue;
        }
        let aircraft_type = data.aircraft_type(route.aircraft_type);
        let block = route_block_minutes(route, data);
        for (direction, market) in [(Direction::Out, route.market_out), (Direction::Back, route.market_back)] {
            let per_week = weekly.get(&(route.id, direction)).copied().unwrap_or(0);
            legs.push(Leg {
                route: route.id,
                market,
                departures: departures_in_month(per_week, days),
                block_minutes: block,
                seats: aircraft_type.seats_standard,
            });
        }
    }

    // Stage 6: demand, for every market at least one leg serves.
    progress(TurnStage::Demand);
    let weeks = f64::from(days) / 7.0;
    let offer_of = |leg: &Leg| {
        let route = &world.routes[leg.route.index()];
        let market = data.market(leg.market);
        let fares = bucket_fares(route.base_fare_cents, data);
        let reference = market.reference_fare_cents as f64;
        Offer {
            weekly_frequency: f64::from(leg.departures) / weeks,
            quality: world.airlines[route.airline.index()]
                .route_quality(route.service_preset.rules(&rules.service).score),
            fare_ratio: SegmentDemand {
                business: fares[rules.share.business.perceived_bucket] as f64 / reference,
                leisure: fares[rules.share.leisure.perceived_bucket] as f64 / reference,
            },
            trip_hours: f64::from(leg.block_minutes) / 60.0,
        }
    };
    let mut legs_by_market: BTreeMap<MarketId, Vec<usize>> = BTreeMap::new();
    for (index, leg) in legs.iter().enumerate() {
        if leg.departures > 0 {
            legs_by_market.entry(leg.market).or_default().push(index);
        }
    }
    let conditions = DemandConditions {
        month_index: date.month_index(),
        business_index: world.economy.business_index,
        growth: growth_factor(date.year, world.settings.demand_growth_per_year),
        curves: &data.season_curves,
        business_curve: data.business_curve,
    };
    let mut demand_rng = stage_rng(world.seed, date.year, date.month, Stage::Demand);
    let sigma = rules.demand.noise_sigma;
    let mut market_demand: BTreeMap<MarketId, SegmentDemand> = BTreeMap::new();
    // Demand won by each leg, indexed like `legs`.
    let mut leg_demand = vec![SegmentDemand::default(); legs.len()];
    for (&market_id, leg_indices) in &legs_by_market {
        let market = data.market(market_id);
        let (origin, destination) = (data.city(market.origin), data.city(market.destination));
        let offers: Vec<Offer> = leg_indices.iter().map(|&i| offer_of(&legs[i])).collect();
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

        // Stage 7 (first half): share allocation.
        let block_hours = f64::from(legs[leg_indices[0]].block_minutes) / 60.0;
        let allocation = allocate(demand, &offers, block_hours, rules);
        for (&i, won) in leg_indices.iter().zip(allocation.per_offer) {
            let route = &world.routes[legs[i].route.index()];
            let ramp = if route.established {
                1.0
            } else {
                ramp_up_factor(route.months_operated, rules)
            };
            leg_demand[i] = won.scaled(ramp);
        }
    }

    // Stage 7 (second half): booking, in route and direction order.
    progress(TurnStage::ShareAndBooking);
    let mut booking_rng = stage_rng(world.seed, date.year, date.month, Stage::Booking);
    let mut settlements = Vec::with_capacity(legs.len());
    for (leg, demand) in legs.iter().zip(&leg_demand) {
        let route = &world.routes[leg.route.index()];
        let per_flight = if leg.departures > 0 {
            demand.scaled(1.0 / f64::from(leg.departures))
        } else {
            SegmentDemand::default()
        };
        let flight = book_flight(
            &FlightInput {
                seats: f64::from(leg.seats),
                overbooking: f64::from(route.overbooking_bp) / 10000.0,
                protection: f64::from(route.protection_bp) / 10000.0,
                business_demand: per_flight.business,
                leisure_demand: per_flight.leisure,
            },
            &rules.booking,
        );
        let fares = bucket_fares(route.base_fare_cents, data);
        settlements.push(match mode {
            SimMode::Live => settle_month(
                &flight,
                leg.departures,
                leg.seats,
                &fares,
                &rules.booking,
                &mut booking_rng,
            ),
            SimMode::Expected => settle_month_expected(&flight, leg.departures, leg.seats, &fares, &rules.booking),
        });
    }

    // Stage 8: operations (no delays or cancellations yet).
    progress(TurnStage::Operations);

    // Stage 9: finance.
    progress(TurnStage::Finance);
    let fuel_index = world.economy.fuel_index;
    let mut route_ledgers: BTreeMap<RouteId, Ledger> = BTreeMap::new();
    let mut route_block_minutes: BTreeMap<RouteId, u64> = BTreeMap::new();
    let mut stats = vec![AirlineStats::default(); airline_count];
    for (leg, settlement) in legs.iter().zip(&settlements) {
        let route = &world.routes[leg.route.index()];
        let preset = route.service_preset.rules(&rules.service);
        let ledger = leg_ledger(
            &LegActivity {
                departures: leg.departures,
                block_minutes: leg.block_minutes,
                distance_km: route.distance_km,
                aircraft_type: data.aircraft_type(route.aircraft_type),
                seats: leg.seats,
                boarded: settlement.boarded,
                denied: settlement.denied,
                ticket_revenue_cents: settlement.ticket_revenue_cents,
            },
            fuel_index,
            preset,
            rules,
        );
        route_ledgers.entry(route.id).or_default().add(&ledger);
        ledgers[route.airline.index()].add(&ledger);
        let block = u64::from(leg.departures) * u64::from(leg.block_minutes);
        *route_block_minutes.entry(route.id).or_default() += block;
        let s = &mut stats[route.airline.index()];
        s.passengers += settlement.boarded;
        s.preset_score_passengers += u64::from(preset.score) * u64::from(settlement.boarded);
        s.denied += settlement.denied;
        s.departures += leg.departures;
        s.block_minutes += block;
        s.seat_km += u64::from(leg.departures) * u64::from(leg.seats) * u64::from(route.distance_km);
        s.passenger_km += u64::from(settlement.boarded) * u64::from(route.distance_km);
    }

    // Airline-level costs: aircraft ownership, overhead and interest.
    let mut fixed = vec![Ledger::default(); airline_count];
    let mut families: Vec<Vec<&str>> = vec![Vec::new(); airline_count];
    for aircraft in &mut world.aircraft {
        if aircraft.status != AircraftStatus::Active || world.airlines[aircraft.airline.index()].bankrupt {
            continue;
        }
        let a = aircraft.airline.index();
        let aircraft_type = data.aircraft_type(aircraft.aircraft_type);
        stats[a].active_aircraft += 1;
        fixed[a].overhead_cents += rules.costs.overhead_cents_per_aircraft;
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
        fixed[a].overhead_cents +=
            rules.costs.overhead_cents_per_month + rules.costs.overhead_cents_per_family * families[a].len() as i64;
        fixed[a].interest_cents += monthly_interest_cents(airline.debt_cents, rules);
        ledgers[a].add(&fixed[a]);
    }

    // Each route carries its block-time share of its airline's fixed costs (for reporting only).
    for (&route_id, ledger) in &mut route_ledgers {
        let a = world.routes[route_id.index()].airline.index();
        let total = stats[a].block_minutes;
        if total == 0 {
            continue;
        }
        let share = route_block_minutes.get(&route_id).copied().unwrap_or(0) as f64 / total as f64;
        let part = |cents: i64| (cents as f64 * share).round() as i64;
        ledger.aircraft_rent_cents += part(fixed[a].aircraft_rent_cents);
        ledger.depreciation_cents += part(fixed[a].depreciation_cents);
        ledger.overhead_cents += part(fixed[a].overhead_cents);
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
        let penalty = (denied_penalty + age_penalty).round().clamp(0.0, 1000.0);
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
            }
        } else {
            airline.negative_cash_turns = 0;
        }
    }
    for route in world.routes.iter_mut().filter(|r| r.is_open) {
        if world.airlines[route.airline.index()].bankrupt {
            route.is_open = false;
        } else {
            route.months_operated += 1;
        }
    }
    for aircraft in world.aircraft.iter_mut().filter(|a| a.status == AircraftStatus::Active) {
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
            }
        })
        .collect();

    let mut routes = Vec::new();
    for first in (0..legs.len()).step_by(2) {
        let route = &world.routes[legs[first].route.index()];
        let direction = |i: usize| {
            let leg = &legs[i];
            DirectionReport {
                market: leg.market,
                market_demand: market_demand.get(&leg.market).map_or(0, |d| d.total().round() as u32),
                route_demand: leg_demand[i].total().round() as u32,
                departures: leg.departures,
                seats: leg.seats,
                settlement: settlements[i],
            }
        };
        routes.push(RouteReport {
            route: route.id,
            airline: route.airline,
            origin: route.origin,
            destination: route.destination,
            aircraft_type: route.aircraft_type,
            directions: [direction(first), direction(first + 1)],
            ledger: route_ledgers.get(&route.id).copied().unwrap_or_default(),
        });
    }

    world.date = date.next();
    TurnReport {
        date,
        business_index: world.economy.business_index,
        fuel_index,
        airlines,
        routes,
        commands: outcomes,
        events,
    }
}

/// Per-airline counters collected during stages 7 and 9.
#[derive(Debug, Clone, Copy, Default)]
struct AirlineStats {
    passengers: u32,
    /// Sum over legs of the route preset score times boarded passengers.
    preset_score_passengers: u64,
    denied: u32,
    departures: u32,
    block_minutes: u64,
    seat_km: u64,
    passenger_km: u64,
    active_aircraft: u32,
}

/// Average age of each airline's active fleet, in years (0 for an empty fleet).
fn average_fleet_age_years(world: &World) -> Vec<f64> {
    let mut totals = vec![(0u64, 0u64); world.airlines.len()];
    for aircraft in world.aircraft.iter().filter(|a| a.status == AircraftStatus::Active) {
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
