//! The monthly turn report: the data source of the month-end report screen
//! and of history charts.
//!
//! Every number is an integer (counts, cents, basis points) except the two
//! economy indices, so reports compare exactly across platforms.

use serde::{Deserialize, Serialize};

use crate::booking::MonthSettlement;
use crate::calendar::GameDate;
use crate::command::{Applied, CommandError};
use crate::finance::Ledger;
use crate::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, MarketId, RouteId};

/// Everything that happened in one simulated month.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct TurnReport {
    /// The month that was simulated.
    pub date: GameDate,
    /// Business-cycle index used this month.
    pub business_index: f64,
    /// Fuel price index used this month.
    pub fuel_index: f64,
    /// One entry per airline, in ID order.
    pub airlines: Vec<AirlineReport>,
    /// One entry per route that was open this month, in ID order.
    pub routes: Vec<RouteReport>,
    /// The result of each submitted command, in submission order.
    pub commands: Vec<CommandOutcome>,
    /// Notable events, in pipeline order.
    pub events: Vec<TurnEvent>,
}

/// Monthly results of one airline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct AirlineReport {
    /// The airline.
    pub airline: AirlineId,
    /// Revenue and costs.
    pub ledger: Ledger,
    /// Cash raised by borrowing minus debt repaid this month. Unit: cents.
    pub net_borrowing_cents: i64,
    /// Cash paid for aircraft this month: order deposits and balances due on
    /// delivery. Unit: cents.
    #[serde(default)]
    pub aircraft_purchases_cents: i64,
    /// Cash received from aircraft sales this month. Unit: cents.
    #[serde(default)]
    pub aircraft_sales_cents: i64,
    /// Cash at the end of the month. Unit: cents.
    pub cash_cents: i64,
    /// Debt at the end of the month. Unit: cents.
    pub debt_cents: i64,
    /// Passengers flown.
    pub passengers: u32,
    /// Departures flown.
    pub departures: u32,
    /// Block time flown. Unit: minutes.
    pub block_minutes: u64,
    /// Available seat-kilometres.
    pub seat_km: u64,
    /// Revenue passenger-kilometres.
    pub passenger_km: u64,
    /// Passenger load factor (passenger-km over seat-km). Unit: basis points.
    pub load_factor_bp: u32,
    /// Passengers denied boarding.
    pub denied_boardings: u32,
    /// Aircraft available this month.
    pub active_aircraft: u32,
    /// Average block time per available aircraft per day. Unit: minutes.
    pub utilization_minutes_per_day: u32,
    /// Service score after this month, 0..=1000.
    pub service_score: u16,
    /// Brand score after this month, 0..=1000.
    pub brand_score: u16,
}

/// Monthly results of one route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RouteReport {
    /// The route.
    pub route: RouteId,
    /// Operating airline.
    pub airline: AirlineId,
    /// First airport.
    pub origin: AirportId,
    /// Second airport.
    pub destination: AirportId,
    /// Aircraft type flying the route.
    pub aircraft_type: AircraftTypeId,
    /// Outbound (index 0) and inbound (index 1) results.
    pub directions: [DirectionReport; 2],
    /// Route revenue and costs, including its block-time share of aircraft
    /// ownership and overhead.
    pub ledger: Ledger,
}

/// Monthly results of one direction of a route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct DirectionReport {
    /// The city-pair market this direction serves.
    pub market: MarketId,
    /// Total market demand this month, all carriers and the outside option.
    pub market_demand: u32,
    /// Passengers who chose this route (after ramp-up), before capacity limits.
    pub route_demand: u32,
    /// Departures flown.
    pub departures: u32,
    /// Installed seats per departure.
    pub seats: u32,
    /// Tickets, no-shows, boardings and ticket revenue.
    pub settlement: MonthSettlement,
}

/// The result of one submitted command.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum CommandOutcome {
    /// The command was applied.
    Applied {
        /// What it changed.
        applied: Applied,
    },
    /// The command was rejected and changed nothing.
    Rejected {
        /// Why.
        error: CommandError,
    },
}

/// A notable event in the month.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum TurnEvent {
    /// An aircraft joined the fleet.
    AircraftDelivered {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// The balance of an aircraft purchase was paid on delivery.
    PurchaseBalancePaid {
        /// The aircraft.
        aircraft: AircraftId,
        /// Amount paid. Unit: cents.
        cents: i64,
    },
    /// A lease reached its end and was extended by the minimum term.
    LeaseExtended {
        /// The aircraft.
        aircraft: AircraftId,
        /// New last month of the lease (turn index).
        lease_end_turn: u32,
    },
    /// The planner could not fit all of a route's round trips onto aircraft;
    /// the route flew fewer this month.
    TripsNotScheduled {
        /// The route.
        route: RouteId,
        /// Round trips per week left out.
        round_trips: u32,
    },
    /// A manual rotation used a route that closed or changed aircraft type,
    /// so the aircraft went back to automatic planning.
    RotationReset {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// An airline ended the month with negative cash.
    NegativeCash {
        /// The airline.
        airline: AirlineId,
        /// Consecutive months with negative cash so far.
        months: u8,
    },
    /// An airline went bankrupt and stopped operating.
    Bankrupt {
        /// The airline.
        airline: AirlineId,
    },
}
