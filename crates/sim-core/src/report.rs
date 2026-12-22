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
use crate::ids::{AircraftId, AirlineId, AirportId, MarketId, RouteId};
use crate::maintenance::CheckKind;
use crate::schedule::Direction;
use crate::slots::SeasonKind;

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
    /// Business-cycle index of each economic region this month, indexed by
    /// [`RegionId`](crate::ids::RegionId). Absent (empty) in reports
    /// written before regions existed.
    #[serde(default)]
    pub region_indices: Vec<f64>,
    /// One entry per airline, in ID order.
    pub airlines: Vec<AirlineReport>,
    /// One entry per route that was open this month, in ID order.
    pub routes: Vec<RouteReport>,
    /// The result of each submitted command, in submission order.
    pub commands: Vec<CommandOutcome>,
    /// Notable events, in pipeline order.
    pub events: Vec<TurnEvent>,
    /// Connecting itineraries flown at hubs this month, by airline, then
    /// inbound and outbound segment. Absent (empty) in reports written
    /// before hubs existed.
    #[serde(default)]
    pub connections: Vec<ConnectionReport>,
    /// Commands the airlines' VPs gave this month and that were applied.
    /// Absent (empty) in reports written before VPs.
    #[serde(default)]
    pub vp_actions: Vec<crate::vp::VpAction>,
    /// What each open airport property earned and cost this month, by
    /// airline, then airport and kind. Absent (empty) in reports written
    /// before airport property existed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub properties: Vec<crate::property::PropertyReport>,
    /// Each airline's passengers per airport this month, by airline, then
    /// airport. Absent (empty) in reports written before airport property.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub airport_passengers: Vec<crate::property::AirportPassengers>,
}

/// One connecting itinerary: passengers who changed aircraft at a hub
/// between two route segments of one airline.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct ConnectionReport {
    /// The airline.
    pub airline: AirlineId,
    /// Where the passengers boarded.
    pub origin: AirportId,
    /// Where they changed aircraft.
    pub hub: AirportId,
    /// Where they got off.
    pub destination: AirportId,
    /// Route of the inbound leg.
    pub first_route: RouteId,
    /// Route of the outbound leg.
    pub second_route: RouteId,
    /// The market served.
    pub market: MarketId,
    /// Inbound flights a week with an onward flight in the connection window.
    pub weekly_connections: u32,
    /// Mean wait at the hub. Unit: minutes.
    pub average_wait_minutes: u32,
    /// Passengers who wanted this itinerary.
    pub demand: u32,
    /// Passengers flown, all cabins.
    pub passengers: u32,
    /// Ticket revenue, split between the two routes by distance. Unit: cents.
    pub revenue_cents: i64,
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
    /// Cash paid for long-lived assets this month: aircraft order deposits
    /// and balances due on delivery, airlines bought and airport property
    /// built. Unit: cents.
    #[serde(default)]
    pub aircraft_purchases_cents: i64,
    /// Cash received from aircraft and property sales this month. Unit: cents.
    #[serde(default)]
    pub aircraft_sales_cents: i64,
    /// Cash at the end of the month. Unit: cents.
    pub cash_cents: i64,
    /// Debt at the end of the month. Unit: cents.
    pub debt_cents: i64,
    /// Passengers flown (a connecting passenger counts once).
    pub passengers: u32,
    /// Passengers among them who connected at a hub.
    #[serde(default)]
    pub connecting_passengers: u32,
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
    /// Legs scheduled this month (flown or cancelled), as simulated in
    /// stage 8. Absent (0) in reports written before M3.
    #[serde(default)]
    pub flights_scheduled: u32,
    /// Legs that departed at most `on_time_minutes` late.
    #[serde(default)]
    pub flights_on_time: u32,
    /// Legs cancelled.
    #[serde(default)]
    pub flights_cancelled: u32,
    /// Legs random events cancelled (part of `flights_cancelled`).
    #[serde(default)]
    pub flights_cancelled_by_events: u32,
    /// Technical failures, covered by a spare aircraft or not.
    #[serde(default)]
    pub technical_failures: u32,
    /// Technical failures a spare aircraft covered.
    #[serde(default)]
    pub spare_swaps: u32,
}

/// Monthly results of one route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
pub struct RouteReport {
    /// The route.
    pub route: RouteId,
    /// Operating airline.
    pub airline: AirlineId,
    /// Airports in outbound order.
    pub stops: Vec<AirportId>,
    /// Every segment in round-trip order.
    pub segments: Vec<SegmentReport>,
    /// Every market served, outbound first, in stop order.
    pub markets: Vec<MarketReport>,
    /// Route revenue and costs, including its block-time share of aircraft
    /// ownership and overhead.
    pub ledger: Ledger,
    /// Legs scheduled this month (flown or cancelled). Absent (0) in
    /// reports written before M3.
    #[serde(default)]
    pub flights_scheduled: u32,
    /// Legs that departed at most `on_time_minutes` late.
    #[serde(default)]
    pub flights_on_time: u32,
    /// Legs cancelled.
    #[serde(default)]
    pub flights_cancelled: u32,
    /// Connecting passengers on board the route's segments (each counted
    /// once per segment flown), not in `markets`.
    #[serde(default)]
    pub connecting_passengers: u32,
    /// The route's demand factor this month: demand over an average month at
    /// a neutral economy. Absent (0) in reports written before M4.
    #[serde(default)]
    pub demand_factor: f64,
    /// Discount seat share the route sold this month. Unit: basis points.
    /// Absent (0) in reports written before M4.
    #[serde(default)]
    pub discount_share_bp: u16,
    /// For a route whose configurations sell at different fare factors,
    /// what each factor sold, lowest factor first; empty otherwise.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fare_groups: Vec<FareGroupReport>,
}

/// What the flights of one fare factor on a route sold in a month.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct FareGroupReport {
    /// Fare factor of the configurations in the group. Unit: basis points.
    pub fare_factor_bp: u16,
    /// Departures on the route's first segment, outbound.
    pub departures: u32,
    /// Seats offered over all segments.
    pub seats: u32,
    /// Passengers flown over all segments (a passenger flying two segments counts twice).
    pub boarded: u32,
    /// Ticket revenue of the passengers who boarded in its markets, connections excluded. Unit: cents.
    pub ticket_revenue_cents: i64,
}

impl RouteReport {
    /// Adds the results of another fare group of the same route: segments,
    /// markets and costs sum; operations and connections are route-wide and
    /// already counted.
    pub(crate) fn merge_group(&mut self, other: &RouteReport) {
        for (mine, theirs) in self.segments.iter_mut().zip(&other.segments) {
            mine.departures += theirs.departures;
            for c in 0..4 {
                mine.seats[c] += theirs.seats[c];
                mine.boarded[c] += theirs.boarded[c];
            }
        }
        for theirs in &other.markets {
            match self.markets.iter_mut().find(|m| {
                m.direction == theirs.direction && m.from_stop == theirs.from_stop && m.to_stop == theirs.to_stop
            }) {
                Some(mine) => mine.add(theirs),
                None => self.markets.push(theirs.clone()),
            }
        }
        self.ledger.add(&other.ledger);
        self.connecting_passengers += other.connecting_passengers;
    }

    /// Passengers flown in all markets.
    pub fn passengers(&self) -> u32 {
        self.markets.iter().map(MarketReport::boarded).sum()
    }

    /// Seats flown over all segments.
    pub fn seats(&self) -> u32 {
        self.segments.iter().map(|s| s.seats.iter().sum::<u32>()).sum()
    }

    /// Departures over all segments.
    pub fn departures(&self) -> u32 {
        self.segments.iter().map(|s| s.departures).sum()
    }

    /// Passenger load factor (passenger-km over seat-km). Unit: basis points.
    pub fn load_factor_bp(&self) -> u32 {
        let (mut seat_km, mut passenger_km) = (0u64, 0u64);
        for s in &self.segments {
            seat_km += u64::from(s.seats.iter().sum::<u32>()) * u64::from(s.distance_km);
            passenger_km += u64::from(s.boarded.iter().sum::<u32>()) * u64::from(s.distance_km);
        }
        (passenger_km * 10000).checked_div(seat_km).unwrap_or(0) as u32
    }

    /// Passengers denied boarding.
    pub fn denied(&self) -> u32 {
        self.markets.iter().map(|m| m.economy.denied).sum()
    }
}

/// Monthly results of one route segment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct SegmentReport {
    /// Segment number in round-trip order.
    pub segment: u8,
    /// Length. Unit: km.
    pub distance_km: u32,
    /// Departures flown.
    pub departures: u32,
    /// Seats flown this month per cabin class (first, business, premium economy, economy).
    pub seats: [u32; 4],
    /// Passengers on board this month per cabin class.
    pub boarded: [u32; 4],
}

/// Monthly results of one market a route serves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct MarketReport {
    /// Outbound or back.
    pub direction: Direction,
    /// Stop index the passengers board at.
    pub from_stop: u8,
    /// Stop index the passengers leave at.
    pub to_stop: u8,
    /// The city-pair market.
    pub market: MarketId,
    /// Airport-to-airport distance. Unit: km.
    pub distance_km: u32,
    /// Total market demand this month, all carriers and the outside option.
    pub market_demand: u32,
    /// Passengers who chose this route (after ramp-up), before capacity limits.
    pub route_demand: u32,
    /// Departures that fly the whole market.
    pub departures: u32,
    /// Economy tickets, no-shows, boardings and ticket revenue.
    pub economy: MonthSettlement,
    /// Passengers flown in first, business and premium economy.
    pub premium_boarded: [u32; 3],
    /// The same per bucket (discount, full); first class sells only the full
    /// bucket. Absent (zero) in reports written before M4.
    #[serde(default)]
    pub premium_sold: [[u32; 2]; 3],
    /// Ticket revenue of the same buckets. Absent (zero) in reports written
    /// before M4. Unit: cents.
    #[serde(default)]
    pub premium_bucket_revenue_cents: [[i64; 2]; 3],
    /// Ticket revenue of first, business and premium economy. Unit: cents.
    pub premium_revenue_cents: i64,
}

impl MarketReport {
    /// Adds another fare group's results in the same market.
    fn add(&mut self, other: &MarketReport) {
        self.route_demand += other.route_demand;
        self.departures += other.departures;
        self.economy.add(&other.economy);
        for c in 0..3 {
            self.premium_boarded[c] += other.premium_boarded[c];
            for b in 0..2 {
                self.premium_sold[c][b] += other.premium_sold[c][b];
                self.premium_bucket_revenue_cents[c][b] += other.premium_bucket_revenue_cents[c][b];
            }
        }
        self.premium_revenue_cents += other.premium_revenue_cents;
    }

    /// Passengers flown in all cabins.
    pub fn boarded(&self) -> u32 {
        self.economy.boarded + self.premium_boarded.iter().sum::<u32>()
    }

    /// Ticket revenue of all cabins. Unit: cents.
    pub fn ticket_revenue_cents(&self) -> i64 {
        self.economy.ticket_revenue_cents + self.premium_revenue_cents
    }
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
    /// An aircraft came back from a cabin refit or retrofit.
    ModificationDone {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// A stored aircraft is back in service.
    AircraftReactivated {
        /// The aircraft.
        aircraft: AircraftId,
    },
    /// A random event started (see [`crate::events`]).
    EventStarted {
        /// The event.
        event: crate::events::WorldEvent,
    },
    /// A slot season began and an airline's seasonal schedules switched to it.
    SeasonalSchedulesApplied {
        /// The airline.
        airline: AirlineId,
        /// The season that began.
        season: SeasonKind,
        /// Routes whose frequency changed.
        routes: u32,
    },
    /// An aircraft's next C or D check is `warning_turns` away.
    CheckAnnounced {
        /// The aircraft.
        aircraft: AircraftId,
        /// The check.
        check: CheckKind,
        /// First month it is in the hangar.
        starts: GameDate,
    },
    /// An aircraft went into the hangar for a C or D check.
    CheckStarted {
        /// The aircraft.
        aircraft: AircraftId,
        /// The check.
        check: CheckKind,
        /// First month it flies again.
        until: GameDate,
        /// Cost of the check. Unit: cents.
        cents: i64,
    },
    /// An aircraft came back from a C or D check.
    CheckDone {
        /// The aircraft.
        aircraft: AircraftId,
        /// The check.
        check: CheckKind,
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
    /// A manual rotation used a route that closed or no longer flies the aircraft's configuration,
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
    /// A property of the airline opens next month.
    PropertyOpened {
        /// The owner.
        airline: AirlineId,
        /// What opens.
        property: crate::property::PropertyKind,
        /// Where.
        airport: crate::ids::AirportId,
    },
    /// A stadium naming rights contract ran out.
    NamingRightsEnded {
        /// The airline that held it.
        airline: AirlineId,
        /// The city.
        city: crate::ids::CityId,
    },
    /// An airline went bankrupt and stopped operating.
    Bankrupt {
        /// The airline.
        airline: AirlineId,
    },
    /// A bankrupt AI airline was listed for sale.
    AirlineListed {
        /// The airline.
        airline: AirlineId,
        /// Asking price. Unit: cents.
        price_cents: i64,
        /// Last month in which it can be bought.
        until: GameDate,
    },
    /// An airline bought a bankrupt AI airline.
    AirlineSold {
        /// The airline that was sold.
        airline: AirlineId,
        /// The buyer.
        buyer: AirlineId,
    },
    /// A bankrupt AI airline's listing ran out unsold; its aircraft left
    /// the market and it is gone.
    AirlineDissolved {
        /// The airline.
        airline: AirlineId,
    },
    /// At a season end, slots used less than the threshold went back to the pool.
    SlotsLost {
        /// The airline.
        airline: AirlineId,
        /// The coordinated airport.
        airport: AirportId,
        /// Slots lost. Unit: weekly movements.
        weekly_movements: u32,
    },
    /// At a season start, a slot request was answered from the pool.
    SlotsAllocated {
        /// The airline.
        airline: AirlineId,
        /// The coordinated airport.
        airport: AirportId,
        /// Slots asked for. Unit: weekly movements.
        requested: u32,
        /// Slots granted. Unit: weekly movements.
        granted: u32,
    },
}
