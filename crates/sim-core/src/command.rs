//! Player and AI commands (turn pipeline stage 1).
//!
//! Every change to the world made by a player or an AI is a [`Command`]. A
//! command is checked by [`validate`] and applied by [`apply`]; both give the
//! same answer for the same world. The UI queues commands during a turn and
//! submits them with [`advance_month`](crate::turn::advance_month), which
//! applies them before simulating the month.

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::aircraft_type::AircraftType;
use crate::finance::{book_value_at_age_cents, lease_rent_at_age_cents};
use crate::game_data::GameData;
use crate::geo::great_circle_km;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, RouteId};
use crate::schedule::{RotationError, RotationLeg, RotationMode, check_rotation, plan_airline};
use crate::world::{Aircraft, AircraftStatus, Ownership, Route, RouteClass, ServicePreset, World};

/// A change requested by a player or an AI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Command {
    /// Opens a route between two airports.
    OpenRoute {
        /// Operating airline.
        airline: AirlineId,
        /// First airport.
        origin: AirportId,
        /// Second airport.
        destination: AirportId,
        /// Aircraft type that flies the route.
        aircraft_type: AircraftTypeId,
        /// Round trips per week (at least 1).
        weekly_round_trips: u16,
        /// Base fare in cents; `None` uses the suggested fare.
        base_fare_cents: Option<i64>,
        /// Service preset; `None` uses the airline's default for the route class.
        #[serde(default)]
        service_preset: Option<ServicePreset>,
    },
    /// Closes a route.
    CloseRoute {
        /// The route.
        route: RouteId,
    },
    /// Changes how many round trips a route flies per week.
    SetFrequency {
        /// The route.
        route: RouteId,
        /// Round trips per week (at least 1).
        weekly_round_trips: u16,
    },
    /// Moves a route to another aircraft type. Manual rotations that use
    /// the route go back to automatic planning.
    SetRouteAircraftType {
        /// The route.
        route: RouteId,
        /// The new type.
        aircraft_type: AircraftTypeId,
    },
    /// Changes a route's economy base fare.
    SetBaseFare {
        /// The route.
        route: RouteId,
        /// New base fare. Unit: cents. Must be within the allowed band around the suggested fare.
        base_fare_cents: i64,
    },
    /// Changes the seats protected for the top fare buckets.
    SetProtection {
        /// The route.
        route: RouteId,
        /// Protected share. Unit: basis points, 0..=10000.
        protection_bp: u16,
    },
    /// Changes a route's overbooking rate.
    SetOverbooking {
        /// The route.
        route: RouteId,
        /// Overbooking rate. Unit: basis points, up to the rules' maximum.
        overbooking_bp: u16,
    },
    /// Changes the service preset of one route.
    SetRouteService {
        /// The route.
        route: RouteId,
        /// The new preset.
        preset: ServicePreset,
    },
    /// Dry-leases one aircraft at the market rent; it arrives after the delivery delay.
    LeaseAircraft {
        /// Leasing airline.
        airline: AirlineId,
        /// Type to lease.
        aircraft_type: AircraftTypeId,
        /// Lease term. Unit: turns; at least the rules' minimum.
        term_turns: u32,
        /// 0 for a new aircraft (types in production only), otherwise the age
        /// of a used one within the type's used age range. Unit: years.
        #[serde(default)]
        age_years: u32,
    },
    /// Returns a leased aircraft; early returns pay a penalty.
    ReturnAircraft {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// Orders one new aircraft from the manufacturer. A deposit is paid now
    /// and the balance on delivery, after the order lead time (gameplay
    /// design doc, "Fleet management").
    BuyAircraft {
        /// Buying airline.
        airline: AirlineId,
        /// Type to order.
        aircraft_type: AircraftTypeId,
        /// 0 to order a new aircraft (types in production only), otherwise the
        /// age of a used one within the type's used age range; a used aircraft
        /// costs its book value at that age and arrives sooner. Unit: years.
        #[serde(default)]
        age_years: u32,
    },
    /// Sells a delivered owned aircraft at its book value less the resale discount.
    SellAircraft {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// Changes the service preset an airline gives new routes of one class.
    /// Existing routes keep theirs.
    SetServiceDefault {
        /// The airline.
        airline: AirlineId,
        /// The route class.
        route_class: RouteClass,
        /// The new default preset.
        preset: ServicePreset,
    },
    /// Gives an aircraft a manual weekly rotation.
    SetRotation {
        /// The aircraft.
        aircraft: AircraftId,
        /// The legs, in any order; see [`check_rotation`] for the constraints.
        legs: Vec<RotationLeg>,
    },
    /// Hands an aircraft's rotation back to the automatic planner.
    SetAutoRotation {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// Borrows money within the airline's credit limit.
    Borrow {
        /// The airline.
        airline: AirlineId,
        /// Amount. Unit: cents, > 0.
        amount_cents: i64,
    },
    /// Repays debt from cash.
    Repay {
        /// The airline.
        airline: AirlineId,
        /// Amount. Unit: cents, > 0 and at most the debt and the cash.
        amount_cents: i64,
    },
}

/// Why a command was rejected.
///
/// Serialised adjacently tagged (`{ "kind": ..., "detail": ... }`) so
/// variants that wrap a single value can be sent to the UI.
#[derive(Debug, Clone, PartialEq, Eq, Error, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", content = "detail", rename_all = "snake_case")]
pub enum CommandError {
    /// The airline does not exist.
    #[error("unknown airline {0:?}")]
    UnknownAirline(AirlineId),
    /// The airline is bankrupt and cannot act.
    #[error("airline {0:?} is bankrupt")]
    AirlineBankrupt(AirlineId),
    /// The airport does not exist.
    #[error("unknown airport {0:?}")]
    UnknownAirport(AirportId),
    /// The aircraft type does not exist.
    #[error("unknown aircraft type {0:?}")]
    UnknownAircraftType(AircraftTypeId),
    /// The route does not exist or is closed.
    #[error("route {0:?} does not exist or is closed")]
    UnknownRoute(RouteId),
    /// The aircraft does not exist or has left the fleet.
    #[error("aircraft {0:?} does not exist or has left the fleet")]
    UnknownAircraft(AircraftId),
    /// An airport is not linked to any city, so it has no demand.
    #[error("airport {0:?} does not serve a city")]
    AirportWithoutCity(AirportId),
    /// Both airports serve the same city.
    #[error("both airports serve the same city")]
    SameCity,
    /// The city pair has no demand (too close, too far, or too small).
    #[error("the city pair is not a market")]
    NotAMarket,
    /// The airline already flies this airport pair.
    #[error("the airline already flies route {0:?} between these airports")]
    DuplicateRoute(RouteId),
    /// The route is longer than the type's range.
    #[error("{distance_km} km is beyond the type's range of {range_km} km")]
    OutOfRange {
        /// Route distance. Unit: km.
        distance_km: u32,
        /// Type range. Unit: km.
        range_km: u32,
    },
    /// A frequency of zero round trips per week.
    #[error("weekly round trips must be at least 1")]
    ZeroFrequency,
    /// After the change the airline's aircraft cannot fly all its routes' round trips.
    #[error("not enough aircraft: {round_trips} weekly round trips of route {route:?} fit no rotation")]
    NotEnoughAircraft {
        /// The first route that cannot be fully flown.
        route: RouteId,
        /// Round trips per week left out.
        round_trips: u32,
    },
    /// A manual rotation breaks a scheduling constraint.
    #[error("invalid rotation: {0}")]
    InvalidRotation(RotationError),
    /// A fare outside the allowed band around the suggested fare.
    #[error("fare {fare_cents} is outside {min_cents}..={max_cents}")]
    FareOutOfBand {
        /// Requested fare. Unit: cents.
        fare_cents: i64,
        /// Lowest allowed fare. Unit: cents.
        min_cents: i64,
        /// Highest allowed fare. Unit: cents.
        max_cents: i64,
    },
    /// A percentage outside its valid range.
    #[error("{field:?} must be at most {max_bp} bp")]
    RateOutOfRange {
        /// Which setting.
        field: RateField,
        /// The maximum. Unit: basis points.
        max_bp: u16,
    },
    /// A lease term below the minimum.
    #[error("lease term must be at least {min_turns} turns")]
    LeaseTooShort {
        /// Minimum term. Unit: turns.
        min_turns: u32,
    },
    /// The type is out of production, so it cannot be had new.
    #[error("aircraft type {0:?} is no longer built")]
    NotInProduction(AircraftTypeId),
    /// No used aircraft of the type is offered at that age.
    #[error("used aircraft of this type are offered from {min_years} to {max_years} years old")]
    UsedAgeNotOffered {
        /// Youngest offered. Unit: years.
        min_years: u32,
        /// Oldest offered. Unit: years.
        max_years: u32,
    },
    /// Only leased, delivered aircraft can be returned.
    #[error("aircraft {0:?} is not a delivered leased aircraft")]
    NotReturnable(AircraftId),
    /// Only delivered owned aircraft can be sold.
    #[error("aircraft {0:?} is not a delivered owned aircraft")]
    NotSellable(AircraftId),
    /// A money amount that is zero, negative or too large.
    #[error("invalid amount: {0:?}")]
    InvalidAmount(AmountProblem),
    /// The airline does not have the cash a payment needs.
    #[error("needs {needed_cents} cents but only {cash_cents} cents are available")]
    NotEnoughCash {
        /// Payment due now. Unit: cents.
        needed_cents: i64,
        /// Cash on hand. Unit: cents.
        cash_cents: i64,
    },
}

/// The setting a [`CommandError::RateOutOfRange`] refers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum RateField {
    /// Protected share of seats.
    Protection,
    /// Overbooking rate.
    Overbooking,
}

/// What is wrong with the amount of a [`CommandError::InvalidAmount`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum AmountProblem {
    /// Zero or negative.
    NotPositive,
    /// More debt than the credit limit allows.
    AboveCreditLimit,
    /// More than the outstanding debt or the cash on hand.
    AboveDebtOrCash,
}

/// A one-off cost or cash movement a command causes, booked in the month's ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Charge {
    /// Marketing for a newly opened route.
    RouteLaunch {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Penalty for returning a leased aircraft early.
    LeaseReturnPenalty {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Deposit paid from cash when ordering an aircraft (a capital payment,
    /// not a cost). [`apply`] already took it from the airline's cash.
    AircraftDeposit {
        /// Paying airline.
        airline: AirlineId,
        /// Amount. Unit: cents.
        cents: i64,
    },
    /// Sale of an owned aircraft. [`apply`] already added the proceeds to
    /// the airline's cash.
    AircraftSale {
        /// Selling airline.
        airline: AirlineId,
        /// Cash received. Unit: cents.
        proceeds_cents: i64,
        /// Book value written off minus the proceeds (a non-cash loss). Unit: cents.
        loss_cents: i64,
    },
}

/// What applying a command changed beyond the world itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct Applied {
    /// The route a successful [`Command::OpenRoute`] created.
    pub new_route: Option<RouteId>,
    /// The aircraft a successful [`Command::LeaseAircraft`] or [`Command::BuyAircraft`] created.
    pub new_aircraft: Option<AircraftId>,
    /// One-off costs to book this month.
    pub charges: Vec<Charge>,
}

/// The airline a command acts for, or `None` if the route or aircraft it
/// names does not exist.
///
/// Callers that act for one airline (the player's session, an AI) use this to
/// refuse commands aimed at another airline's routes or aircraft.
pub fn acting_airline(world: &World, command: &Command) -> Option<AirlineId> {
    match command {
        Command::OpenRoute { airline, .. }
        | Command::LeaseAircraft { airline, .. }
        | Command::BuyAircraft { airline, .. }
        | Command::SetServiceDefault { airline, .. }
        | Command::Borrow { airline, .. }
        | Command::Repay { airline, .. } => Some(*airline),
        Command::CloseRoute { route }
        | Command::SetFrequency { route, .. }
        | Command::SetRouteAircraftType { route, .. }
        | Command::SetBaseFare { route, .. }
        | Command::SetProtection { route, .. }
        | Command::SetOverbooking { route, .. }
        | Command::SetRouteService { route, .. } => world.route(*route).map(|r| r.airline),
        Command::ReturnAircraft { aircraft }
        | Command::SellAircraft { aircraft }
        | Command::SetRotation { aircraft, .. }
        | Command::SetAutoRotation { aircraft } => world.aircraft.get(aircraft.index()).map(|a| a.airline),
    }
}

/// Checks a command without changing the world.
///
/// # Errors
/// The [`CommandError`] [`apply`] would return.
pub fn validate(world: &World, data: &GameData, command: &Command) -> Result<(), CommandError> {
    let mut scratch = world.clone();
    apply(&mut scratch, data, command).map(|_| ())
}

/// Applies a command to the world.
///
/// The world is unchanged when an error is returned.
///
/// # Errors
/// A [`CommandError`] describing the first rule the command breaks.
pub fn apply(world: &mut World, data: &GameData, command: &Command) -> Result<Applied, CommandError> {
    let mut next = world.clone();
    let applied = apply_unchecked(&mut next, data, command)?;
    check_schedule(&next, data, command)?;
    *world = next;
    Ok(applied)
}

fn active_airline(world: &World, id: AirlineId) -> Result<(), CommandError> {
    match world.airline(id) {
        None => Err(CommandError::UnknownAirline(id)),
        Some(a) if a.bankrupt => Err(CommandError::AirlineBankrupt(id)),
        Some(_) => Ok(()),
    }
}

fn open_route_mut(world: &mut World, id: RouteId) -> Result<&mut Route, CommandError> {
    let route = world
        .routes
        .get(id.index())
        .filter(|r| r.is_open)
        .ok_or(CommandError::UnknownRoute(id))?;
    active_airline(world, route.airline)?;
    world.routes.get_mut(id.index()).ok_or(CommandError::UnknownRoute(id))
}

fn check_type(data: &GameData, id: AircraftTypeId) -> Result<(), CommandError> {
    if id.index() < data.aircraft_types.len() {
        Ok(())
    } else {
        Err(CommandError::UnknownAircraftType(id))
    }
}

/// Checks that an aircraft of `aircraft_type` is offered at `age_years`
/// (0 = new) and returns the delivery delay. Unit: turns.
fn check_offer(
    data: &GameData,
    aircraft_type: AircraftTypeId,
    age_years: u32,
    new_delivery_turns: u32,
) -> Result<u32, CommandError> {
    let t = data.aircraft_type(aircraft_type);
    if age_years == 0 {
        return if t.in_production {
            Ok(new_delivery_turns)
        } else {
            Err(CommandError::NotInProduction(aircraft_type))
        };
    }
    let (min_years, max_years) = used_age_range(t, data);
    if (min_years..=max_years).contains(&age_years) {
        Ok(data.rules.fleet.used_delivery_turns)
    } else {
        Err(CommandError::UsedAgeNotOffered { min_years, max_years })
    }
}

/// Ages of used aircraft of a type on the market: the type's own range,
/// capped by the rules' oldest age. Unit: years. The range may be empty
/// (min > max) when the cap is below the type's youngest used aircraft.
pub fn used_age_range(aircraft_type: &AircraftType, data: &GameData) -> (u32, u32) {
    (
        aircraft_type.used_min_age_years,
        aircraft_type
            .used_max_age_years
            .min(data.rules.fleet.used_max_age_years),
    )
}

fn check_range(data: &GameData, aircraft_type: AircraftTypeId, distance_km: u32) -> Result<(), CommandError> {
    let range_km = data.aircraft_type(aircraft_type).range_km;
    if distance_km > range_km {
        Err(CommandError::OutOfRange { distance_km, range_km })
    } else {
        Ok(())
    }
}

/// The band of base fares a route may charge.
pub fn fare_band(distance_km: u32, data: &GameData) -> (i64, i64, i64) {
    let suggested = data.rules.reference_fare_cents(f64::from(distance_km));
    let adjustment = data.rules.fares.max_adjustment;
    let min = (suggested as f64 * (1.0 - adjustment)).ceil() as i64;
    let max = (suggested as f64 * (1.0 + adjustment)).floor() as i64;
    (suggested, min, max)
}

fn check_fare(fare_cents: i64, distance_km: u32, data: &GameData) -> Result<(), CommandError> {
    let (_, min_cents, max_cents) = fare_band(distance_km, data);
    if (min_cents..=max_cents).contains(&fare_cents) {
        Ok(())
    } else {
        Err(CommandError::FareOutOfBand {
            fare_cents,
            min_cents,
            max_cents,
        })
    }
}

/// Rejects commands after which the planner cannot fly every round trip.
fn check_schedule(world: &World, data: &GameData, command: &Command) -> Result<(), CommandError> {
    let airline = match command {
        Command::OpenRoute { airline, .. } => *airline,
        Command::SetFrequency { route, .. } | Command::SetRouteAircraftType { route, .. } => {
            world.routes[route.index()].airline
        }
        Command::ReturnAircraft { aircraft }
        | Command::SellAircraft { aircraft }
        | Command::SetRotation { aircraft, .. }
        | Command::SetAutoRotation { aircraft } => world.aircraft[aircraft.index()].airline,
        _ => return Ok(()),
    };
    match plan_airline(world, data, airline).unscheduled.into_iter().next() {
        Some((route, round_trips)) => Err(CommandError::NotEnoughAircraft { route, round_trips }),
        None => Ok(()),
    }
}

/// Puts aircraft whose manual rotation uses `route` back on automatic planning.
fn reset_rotations_using(world: &mut World, route: RouteId) {
    for aircraft in &mut world.aircraft {
        if aircraft.rotation_mode == RotationMode::Manual && aircraft.rotation.iter().any(|l| l.route == route) {
            aircraft.rotation_mode = RotationMode::Auto;
            aircraft.rotation.clear();
        }
    }
}

/// The aircraft, if it exists, has not left the fleet and its airline can act.
fn fleet_aircraft(world: &World, id: AircraftId) -> Result<&Aircraft, CommandError> {
    let aircraft = world
        .aircraft
        .get(id.index())
        .filter(|a| a.status != AircraftStatus::Gone)
        .ok_or(CommandError::UnknownAircraft(id))?;
    active_airline(world, aircraft.airline)?;
    Ok(aircraft)
}

fn apply_unchecked(world: &mut World, data: &GameData, command: &Command) -> Result<Applied, CommandError> {
    let rules = &data.rules;
    let mut applied = Applied::default();
    match *command {
        Command::OpenRoute {
            airline,
            origin,
            destination,
            aircraft_type,
            weekly_round_trips,
            base_fare_cents,
            service_preset,
        } => {
            active_airline(world, airline)?;
            check_type(data, aircraft_type)?;
            for airport in [origin, destination] {
                if airport.index() >= data.airports.len() {
                    return Err(CommandError::UnknownAirport(airport));
                }
            }
            let city_of = |a: AirportId| data.airport_city[a.index()].ok_or(CommandError::AirportWithoutCity(a));
            let (origin_city, destination_city) = (city_of(origin)?, city_of(destination)?);
            if origin_city == destination_city {
                return Err(CommandError::SameCity);
            }
            let market_out = data
                .market_id(origin_city, destination_city)
                .ok_or(CommandError::NotAMarket)?;
            let market_back = data
                .market_id(destination_city, origin_city)
                .ok_or(CommandError::NotAMarket)?;
            if let Some(existing) = world.open_routes(airline).find(|r| {
                (r.origin, r.destination) == (origin, destination) || (r.origin, r.destination) == (destination, origin)
            }) {
                return Err(CommandError::DuplicateRoute(existing.id));
            }
            if weekly_round_trips == 0 {
                return Err(CommandError::ZeroFrequency);
            }
            let distance_km =
                great_circle_km(data.airport(origin).position, data.airport(destination).position).round() as u32;
            check_range(data, aircraft_type, distance_km)?;
            let (suggested, _, _) = fare_band(distance_km, data);
            let fare = base_fare_cents.unwrap_or(suggested);
            check_fare(fare, distance_km, data)?;
            let id = RouteId(world.routes.len() as u32);
            world.routes.push(Route {
                id,
                airline,
                origin,
                destination,
                origin_city,
                destination_city,
                market_out,
                market_back,
                distance_km,
                aircraft_type,
                weekly_round_trips,
                base_fare_cents: fare,
                protection_bp: rules.booking.default_protection_bp,
                service_preset: service_preset.unwrap_or_else(|| {
                    world.airlines[airline.index()]
                        .service_defaults
                        .preset(RouteClass::of(distance_km, &rules.service.route_class))
                }),
                overbooking_bp: rules.booking.default_overbooking_bp,
                established: false,
                months_operated: 0,
                is_open: true,
            });
            applied.new_route = Some(id);
            applied.charges.push(Charge::RouteLaunch {
                airline,
                cents: rules.costs.route_launch_cents,
            });
        }
        Command::CloseRoute { route } => {
            open_route_mut(world, route)?.is_open = false;
            reset_rotations_using(world, route);
        }
        Command::SetFrequency {
            route,
            weekly_round_trips,
        } => {
            if weekly_round_trips == 0 {
                return Err(CommandError::ZeroFrequency);
            }
            open_route_mut(world, route)?.weekly_round_trips = weekly_round_trips;
        }
        Command::SetRouteAircraftType { route, aircraft_type } => {
            check_type(data, aircraft_type)?;
            let r = open_route_mut(world, route)?;
            check_range(data, aircraft_type, r.distance_km)?;
            r.aircraft_type = aircraft_type;
            reset_rotations_using(world, route);
        }
        Command::SetBaseFare { route, base_fare_cents } => {
            let r = open_route_mut(world, route)?;
            check_fare(base_fare_cents, r.distance_km, data)?;
            r.base_fare_cents = base_fare_cents;
        }
        Command::SetProtection { route, protection_bp } => {
            if protection_bp > 10000 {
                return Err(CommandError::RateOutOfRange {
                    field: RateField::Protection,
                    max_bp: 10000,
                });
            }
            open_route_mut(world, route)?.protection_bp = protection_bp;
        }
        Command::SetOverbooking { route, overbooking_bp } => {
            let max_bp = rules.booking.max_overbooking_bp;
            if overbooking_bp > max_bp {
                return Err(CommandError::RateOutOfRange {
                    field: RateField::Overbooking,
                    max_bp,
                });
            }
            open_route_mut(world, route)?.overbooking_bp = overbooking_bp;
        }
        Command::SetRouteService { route, preset } => {
            open_route_mut(world, route)?.service_preset = preset;
        }
        Command::LeaseAircraft {
            airline,
            aircraft_type,
            term_turns,
            age_years,
        } => {
            active_airline(world, airline)?;
            check_type(data, aircraft_type)?;
            let min_turns = rules.fleet.dry_lease_min_term_turns;
            if term_turns < min_turns {
                return Err(CommandError::LeaseTooShort { min_turns });
            }
            let delivery_turns = check_offer(data, aircraft_type, age_years, rules.fleet.dry_lease_delivery_turns)?;
            let age_months = age_years * 12;
            let delivery_turn = world.date.turn_index() + delivery_turns;
            let id = AircraftId(world.aircraft.len() as u32);
            world.aircraft.push(Aircraft {
                id,
                airline,
                aircraft_type,
                ownership: Ownership::DryLease {
                    rent_cents_per_month: lease_rent_at_age_cents(data.aircraft_type(aircraft_type), age_months, rules),
                    lease_end_turn: delivery_turn + term_turns - 1,
                },
                age_months,
                status: AircraftStatus::OnOrder {
                    delivery_turn,
                    balance_due_cents: 0,
                },
                rotation_mode: RotationMode::Auto,
                rotation: Vec::new(),
            });
            applied.new_aircraft = Some(id);
        }
        Command::ReturnAircraft { aircraft } => {
            let turn = world.date.turn_index();
            let a = fleet_aircraft(world, aircraft)?;
            let (rent, end) = match (a.ownership, a.status) {
                (
                    Ownership::DryLease {
                        rent_cents_per_month,
                        lease_end_turn,
                    },
                    AircraftStatus::Active,
                ) => (rent_cents_per_month, lease_end_turn),
                _ => return Err(CommandError::NotReturnable(aircraft)),
            };
            // The current month is still flown and paid; the rest of the term is owed.
            let months_left = i64::from(end.saturating_sub(turn));
            let penalty = (months_left as f64 * rent as f64 * rules.fleet.early_return_penalty_share).round() as i64;
            let airline = a.airline;
            let gone = &mut world.aircraft[aircraft.index()];
            gone.status = AircraftStatus::Gone;
            gone.rotation_mode = RotationMode::Auto;
            gone.rotation.clear();
            if penalty > 0 {
                applied.charges.push(Charge::LeaseReturnPenalty {
                    airline,
                    cents: penalty,
                });
            }
        }
        Command::BuyAircraft {
            airline,
            aircraft_type,
            age_years,
        } => {
            active_airline(world, airline)?;
            check_type(data, aircraft_type)?;
            let delivery_turns = check_offer(data, aircraft_type, age_years, rules.fleet.purchase_delivery_turns)?;
            let age_months = age_years * 12;
            let price = book_value_at_age_cents(data.aircraft_type(aircraft_type), age_months, rules);
            let deposit = purchase_deposit_cents(price, data);
            let cash_cents = world.airlines[airline.index()].cash_cents;
            if deposit > cash_cents {
                return Err(CommandError::NotEnoughCash {
                    needed_cents: deposit,
                    cash_cents,
                });
            }
            let delivery_turn = world.date.turn_index() + delivery_turns;
            let id = AircraftId(world.aircraft.len() as u32);
            world.aircraft.push(Aircraft {
                id,
                airline,
                aircraft_type,
                ownership: Ownership::Owned {
                    book_value_cents: price,
                },
                age_months,
                status: AircraftStatus::OnOrder {
                    delivery_turn,
                    balance_due_cents: price - deposit,
                },
                rotation_mode: RotationMode::Auto,
                rotation: Vec::new(),
            });
            world.airlines[airline.index()].cash_cents -= deposit;
            applied.new_aircraft = Some(id);
            if deposit > 0 {
                applied.charges.push(Charge::AircraftDeposit {
                    airline,
                    cents: deposit,
                });
            }
        }
        Command::SellAircraft { aircraft } => {
            let a = fleet_aircraft(world, aircraft)?;
            let book_value = match (a.ownership, a.status) {
                (Ownership::Owned { book_value_cents }, AircraftStatus::Active) => book_value_cents,
                _ => return Err(CommandError::NotSellable(aircraft)),
            };
            let airline = a.airline;
            let proceeds = sale_proceeds_cents(book_value, data);
            let gone = &mut world.aircraft[aircraft.index()];
            gone.status = AircraftStatus::Gone;
            gone.rotation_mode = RotationMode::Auto;
            gone.rotation.clear();
            gone.ownership = Ownership::Owned { book_value_cents: 0 };
            world.airlines[airline.index()].cash_cents += proceeds;
            applied.charges.push(Charge::AircraftSale {
                airline,
                proceeds_cents: proceeds,
                loss_cents: book_value - proceeds,
            });
        }
        Command::SetRotation { aircraft, ref legs } => {
            let a = fleet_aircraft(world, aircraft)?;
            let sorted = check_rotation(world, data, a, legs).map_err(CommandError::InvalidRotation)?;
            let a = &mut world.aircraft[aircraft.index()];
            a.rotation_mode = RotationMode::Manual;
            a.rotation = sorted;
        }
        Command::SetAutoRotation { aircraft } => {
            fleet_aircraft(world, aircraft)?;
            let a = &mut world.aircraft[aircraft.index()];
            a.rotation_mode = RotationMode::Auto;
            a.rotation.clear();
        }
        Command::SetServiceDefault {
            airline,
            route_class,
            preset,
        } => {
            active_airline(world, airline)?;
            world.airlines[airline.index()]
                .service_defaults
                .set(route_class, preset);
        }
        Command::Borrow { airline, amount_cents } => {
            active_airline(world, airline)?;
            if amount_cents <= 0 {
                return Err(CommandError::InvalidAmount(AmountProblem::NotPositive));
            }
            let limit = credit_limit_cents(world, data, airline);
            let a = &mut world.airlines[airline.index()];
            if a.debt_cents.saturating_add(amount_cents) > limit {
                return Err(CommandError::InvalidAmount(AmountProblem::AboveCreditLimit));
            }
            a.debt_cents += amount_cents;
            a.cash_cents += amount_cents;
        }
        Command::Repay { airline, amount_cents } => {
            active_airline(world, airline)?;
            let a = &mut world.airlines[airline.index()];
            if amount_cents <= 0 || amount_cents > a.debt_cents || amount_cents > a.cash_cents {
                return Err(CommandError::InvalidAmount(if amount_cents <= 0 {
                    AmountProblem::NotPositive
                } else {
                    AmountProblem::AboveDebtOrCash
                }));
            }
            a.debt_cents -= amount_cents;
            a.cash_cents -= amount_cents;
        }
    }
    Ok(applied)
}

/// Deposit paid when ordering a new aircraft at this list price: the rules'
/// deposit share, rounded to whole cents.
pub fn purchase_deposit_cents(list_price_cents: i64, data: &GameData) -> i64 {
    (list_price_cents as f64 * data.rules.fleet.purchase_deposit_share).round() as i64
}

/// Cash an owned aircraft with this book value sells for: the book value
/// less the rules' resale discount, rounded to whole cents.
pub fn sale_proceeds_cents(book_value_cents: i64, data: &GameData) -> i64 {
    (book_value_cents as f64 * (1.0 - data.rules.fleet.resale_discount)).round() as i64
}

/// Most debt an airline may carry: a base credit line plus a share of its
/// owned aircraft's book value.
pub fn credit_limit_cents(world: &World, data: &GameData, airline: AirlineId) -> i64 {
    let owned_value: i64 = world
        .aircraft
        .iter()
        .filter(|a| a.airline == airline && a.status == AircraftStatus::Active)
        .map(|a| match a.ownership {
            Ownership::Owned { book_value_cents } => book_value_cents,
            Ownership::DryLease { .. } => 0,
        })
        .sum();
    let finance = &data.rules.finance;
    finance.base_credit_cents + (owned_value as f64 * finance.loan_to_value).floor() as i64
}
