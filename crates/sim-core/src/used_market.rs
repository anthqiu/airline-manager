//! The used aircraft market: individual aircraft on offer each month.
//!
//! Like a used-car site, the market lists single airframes, each with its own
//! age, check history, price and rent; the player filters the stock
//! ([`used_market`]) and buys or leases one of them
//! ([`Command::BuyUsedAircraft`](crate::command::Command::BuyUsedAircraft),
//! [`Command::LeaseUsedAircraft`](crate::command::Command::LeaseUsedAircraft)).
//!
//! The stock is not stored. Every aircraft type has
//! `used_market.listings_per_age_year` places for each year of age it is
//! offered at ([`used_age_range`]). An aircraft stays in its place for
//! `used_market.listing_turns` and is then replaced by another one, so
//! `(type, age, place, number)` identifies it and everything about it
//! follows from the save's seed. Only the aircraft taken off the market are
//! recorded, in [`World::used_aircraft_taken`]; their places stay empty until
//! the next replacement. Places change over in different months, so some of
//! the stock is new every month.
//!
//! While an aircraft is for sale its age and check clocks stand still, as for
//! an aircraft in storage: its first checks are counted from its delivery.
//!
//! # Determinism
//! Each listing draws from its own ChaCha8 stream derived from the seed and
//! its ID ([`listing_rng`]), so neither filters nor purchases change what the
//! rest of the stock looks like.

use std::cmp::Reverse;

use rand_chacha::ChaCha8Rng;
use serde::{Deserialize, Serialize};

use crate::aircraft_type::AircraftType;
use crate::calendar::GameDate;
use crate::command::{delivery_turns, purchase_deposit_cents, used_age_range};
use crate::finance::{book_value_at_age_cents, lease_rent_at_age_cents};
use crate::game_data::GameData;
use crate::ids::AircraftTypeId;
use crate::maintenance::{CheckKind, check_cost_cents};
use crate::rng::{below, listing_rng, unit_f64};
use crate::world::World;

/// Identifies one aircraft on the used market.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsedListingId {
    /// Its type.
    pub aircraft_type: AircraftTypeId,
    /// Its age in whole years, rounded down.
    pub age_years: u32,
    /// Place on the market among aircraft of the same type and age.
    pub place: u32,
    /// Number of aircraft that held the place before it.
    pub number: u32,
}

/// A used aircraft on offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UsedListing {
    /// Its ID.
    pub id: UsedListingId,
    /// Age of the airframe. Unit: months.
    pub age_months: u32,
    /// Turns from its delivery to its first C check, at least 1.
    pub c_check_in_turns: u32,
    /// Turns from its delivery to its first D check, at least 1.
    pub d_check_in_turns: u32,
    /// Asking price. Unit: cents.
    pub price_cents: i64,
    /// Asking dry-lease rent. Unit: cents per month.
    pub rent_cents_per_month: i64,
    /// Price of an average aircraft of its type and age. Unit: cents.
    pub average_price_cents: i64,
    /// Last turn it is on offer (inclusive).
    pub until_turn: u32,
}

/// The number of the aircraft holding a place at `turn`, and the last turn it does.
fn occupant(aircraft_type: AircraftTypeId, age_years: u32, place: u32, turn: u32, data: &GameData) -> (u32, u32) {
    let rules = &data.rules.used_market;
    // Spread the change-over of the places over the months: evenly within
    // one type and age, and shifted from one type or age to the next.
    let shift =
        (aircraft_type.0 + age_years + place * rules.listing_turns / rules.listings_per_age_year) % rules.listing_turns;
    let shifted = turn + shift;
    let number = shifted / rules.listing_turns;
    (number, turn + rules.listing_turns - 1 - shifted % rules.listing_turns)
}

/// How far an aircraft of this age is through its check intervals.
///
/// The D check is due at a fixed age for the first time; after that the
/// aircraft's history decides. A D check includes a C check, so the last C
/// check is never older than the last D check.
///
/// # Returns
/// Months since the last C and D checks (or since it was built).
fn months_since_checks(age_months: u32, rng: &mut ChaCha8Rng, data: &GameData) -> (u32, u32) {
    let rules = &data.rules.maintenance;
    let mut draw = |bound: u32| below(rng, u64::from(bound)) as u32;
    let since_d = if age_months < rules.d_check_interval_turns {
        age_months
    } else {
        draw(rules.d_check_interval_turns)
    };
    let since_c = draw(rules.c_check_interval_turns.min(since_d + 1));
    (since_c, since_d)
}

/// Rounds an amount to the nearest multiple of `step`, but not to zero.
fn round_to(cents: f64, step: i64) -> i64 {
    ((cents / step as f64).round() as i64).max(1) * step
}

/// Builds the aircraft with this ID, without checking that it is on offer.
fn build_listing(seed: u64, id: UsedListingId, until_turn: u32, data: &GameData) -> UsedListing {
    let rules = &data.rules;
    let market = &rules.used_market;
    let t = data.aircraft_type(id.aircraft_type);
    let mut rng = listing_rng(seed, &t.type_code, [id.age_years, id.place, id.number]);

    let age_months = id.age_years * 12 + below(&mut rng, 12) as u32;
    let (since_c, since_d) = months_since_checks(age_months, &mut rng, data);
    let (c_interval, d_interval) = (
        rules.maintenance.c_check_interval_turns,
        rules.maintenance.d_check_interval_turns,
    );
    let d_check_in_turns = d_interval - since_d;
    let mut c_check_in_turns = c_interval - since_c;
    if c_check_in_turns >= d_check_in_turns {
        // The D check comes first and restarts the C interval.
        c_check_in_turns = d_check_in_turns + c_interval;
    }

    // An aircraft fresh from a check is worth more than the average one of
    // its age, which is halfway to the next, by the share of the check it
    // saves the buyer. Up to the first D check every aircraft of the age is
    // equally far, so there is nothing to compare.
    let half_used = |since: u32, interval: u32| 0.5 - f64::from(since) / f64::from(interval);
    let mut checks_cents =
        check_cost_cents(t, CheckKind::C, &rules.maintenance) as f64 * half_used(since_c, c_interval);
    if age_months >= d_interval {
        checks_cents += check_cost_cents(t, CheckKind::D, &rules.maintenance) as f64 * half_used(since_d, d_interval);
    }
    let average_price_cents = book_value_at_age_cents(t, age_months, rules);
    let haggle = (unit_f64(&mut rng) * 2.0 - 1.0) * market.price_spread;
    let price = average_price_cents as f64 * (1.0 + haggle) + checks_cents * market.check_value_share;
    let price = price.min(t.list_price_cents as f64);
    // The lessor asks for the same premium or discount as the seller.
    let rent = lease_rent_at_age_cents(t, age_months, rules) as f64 * price / average_price_cents as f64;
    let rent = rent.min(t.dry_lease_cents_per_month as f64);
    UsedListing {
        id,
        age_months,
        c_check_in_turns,
        d_check_in_turns,
        price_cents: round_to(price, market.price_step_cents),
        rent_cents_per_month: round_to(rent, market.rent_step_cents),
        average_price_cents,
        until_turn,
    }
}

/// Whether a listing's place is still held by it in the world's current month.
fn is_current(id: UsedListingId, turn: u32, data: &GameData) -> bool {
    occupant(id.aircraft_type, id.age_years, id.place, turn, data).0 == id.number
}

/// The aircraft with this ID, if it is on offer in the current month.
pub fn find_listing(world: &World, data: &GameData, id: UsedListingId) -> Option<UsedListing> {
    let t = data.aircraft_types.get(id.aircraft_type.index())?;
    let (min_years, max_years) = used_age_range(t, data);
    let turn = world.date.turn_index();
    let is_offered = (min_years..=max_years).contains(&id.age_years)
        && id.place < data.rules.used_market.listings_per_age_year
        && is_current(id, turn, data)
        && world.used_aircraft_taken.binary_search(&id).is_err();
    is_offered.then(|| {
        let (_, until_turn) = occupant(id.aircraft_type, id.age_years, id.place, turn, data);
        build_listing(world.seed, id, until_turn, data)
    })
}

/// Takes an aircraft off the market after it was bought or leased.
pub(crate) fn take_listing(world: &mut World, id: UsedListingId) {
    if let Err(index) = world.used_aircraft_taken.binary_search(&id) {
        world.used_aircraft_taken.insert(index, id);
    }
}

/// Forgets the taken aircraft whose places are held by others by now. Called
/// when a new month starts.
pub(crate) fn forget_replaced(world: &mut World, data: &GameData) {
    let turn = world.date.turn_index();
    world.used_aircraft_taken.retain(|&id| is_current(id, turn, data));
}

/// Every aircraft of a type on offer in the current month.
fn listings_of<'a>(
    world: &'a World,
    data: &'a GameData,
    t: &'a AircraftType,
) -> impl Iterator<Item = UsedListing> + 'a {
    let (min_years, max_years) = used_age_range(t, data);
    let turn = world.date.turn_index();
    (min_years..=max_years)
        .flat_map(move |age_years| (0..data.rules.used_market.listings_per_age_year).map(move |p| (age_years, p)))
        .filter_map(move |(age_years, place)| {
            let (number, until_turn) = occupant(t.id, age_years, place, turn, data);
            let id = UsedListingId {
                aircraft_type: t.id,
                age_years,
                place,
                number,
            };
            let is_taken = world.used_aircraft_taken.binary_search(&id).is_ok();
            (!is_taken).then(|| build_listing(world.seed, id, until_turn, data))
        })
}

/// Order of the search results.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum UsedMarketSort {
    /// Cheapest to buy first.
    #[default]
    Price,
    /// Cheapest to lease first.
    Rent,
    /// Youngest first.
    Age,
    /// Longest time to the first check first.
    NextCheck,
}

/// What the player is looking for; an absent field does not restrict.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsedMarketFilter {
    /// Manufacturer, as in the catalogue.
    pub manufacturer: Option<String>,
    /// Aircraft type.
    pub aircraft_type: Option<AircraftTypeId>,
    /// The type can be fitted with at least this many seats.
    pub min_seats: Option<u32>,
    /// Shortest range without retrofits. Unit: km.
    pub min_range_km: Option<u32>,
    /// Oldest age. Unit: years; an aircraft of exactly this age matches.
    pub max_age_years: Option<u32>,
    /// Highest price. Unit: cents.
    pub max_price_cents: Option<i64>,
    /// Highest rent. Unit: cents per month.
    pub max_rent_cents: Option<i64>,
    /// No C or D check for at least this long after delivery. Unit: turns.
    pub min_check_in_turns: Option<u32>,
}

impl UsedMarketFilter {
    fn matches_type(&self, t: &AircraftType) -> bool {
        self.manufacturer.as_ref().is_none_or(|m| *m == t.manufacturer)
            && self.aircraft_type.is_none_or(|id| id == t.id)
            && self.min_seats.is_none_or(|seats| t.seats_max >= seats)
            && self.min_range_km.is_none_or(|km| t.range_km >= km)
    }

    fn matches(&self, listing: &UsedListing) -> bool {
        self.max_age_years.is_none_or(|years| listing.age_months <= years * 12)
            && self.max_price_cents.is_none_or(|cents| listing.price_cents <= cents)
            && self
                .max_rent_cents
                .is_none_or(|cents| listing.rent_cents_per_month <= cents)
            && self
                .min_check_in_turns
                .is_none_or(|turns| next_check_in_turns(listing) >= turns)
    }
}

fn next_check_in_turns(listing: &UsedListing) -> u32 {
    listing.c_check_in_turns.min(listing.d_check_in_turns)
}

/// When an aircraft joins the fleet and has its first checks, under one kind of contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsedListingDates {
    /// Month it is delivered.
    pub delivery: GameDate,
    /// Month its first C check starts.
    pub c_check: GameDate,
    /// Month its first D check starts.
    pub d_check: GameDate,
}

/// A used aircraft on offer, as shown in the search results.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsedListingView {
    /// ID to buy or lease it with.
    pub id: UsedListingId,
    /// Age of the airframe. Unit: months.
    pub age_months: u32,
    /// Asking price. Unit: cents.
    pub price_cents: i64,
    /// Deposit due when signing the purchase, without retrofits. Unit: cents.
    pub deposit_cents: i64,
    /// Asking rent. Unit: cents per month.
    pub rent_cents_per_month: i64,
    /// Price against the average aircraft of its type and age: negative
    /// when cheaper. Unit: basis points.
    pub price_difference_bp: i32,
    /// Turns from delivery to the first C check.
    pub c_check_in_turns: u32,
    /// Turns from delivery to the first D check.
    pub d_check_in_turns: u32,
    /// Cost of a C check of its type. Unit: cents.
    pub c_check_cost_cents: i64,
    /// Cost of a D check of its type. Unit: cents.
    pub d_check_cost_cents: i64,
    /// Turns it stays on offer, this one included.
    pub turns_left: u32,
    /// Dates if it is bought now.
    pub bought: UsedListingDates,
    /// Dates if it is leased now.
    pub leased: UsedListingDates,
}

/// Search results: the first aircraft that match, and how many there are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts", derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "camelCase")]
pub struct UsedMarketPage {
    /// Number of aircraft that match.
    pub total: u32,
    /// The first of them, in the order asked for.
    pub listings: Vec<UsedListingView>,
}

fn listing_view(listing: &UsedListing, turn: u32, data: &GameData) -> UsedListingView {
    let t = data.aircraft_type(listing.id.aircraft_type);
    let dates = |is_lease: bool| {
        let delivery_turn = turn + delivery_turns(is_lease, listing.id.age_years.max(1), data);
        UsedListingDates {
            delivery: GameDate::from_turn_index(delivery_turn),
            c_check: GameDate::from_turn_index(delivery_turn + listing.c_check_in_turns),
            d_check: GameDate::from_turn_index(delivery_turn + listing.d_check_in_turns),
        }
    };
    let average = listing.average_price_cents as f64;
    UsedListingView {
        id: listing.id,
        age_months: listing.age_months,
        price_cents: listing.price_cents,
        deposit_cents: purchase_deposit_cents(listing.price_cents, data),
        rent_cents_per_month: listing.rent_cents_per_month,
        price_difference_bp: ((listing.price_cents as f64 - average) / average * 10000.0).round() as i32,
        c_check_in_turns: listing.c_check_in_turns,
        d_check_in_turns: listing.d_check_in_turns,
        c_check_cost_cents: check_cost_cents(t, CheckKind::C, &data.rules.maintenance),
        d_check_cost_cents: check_cost_cents(t, CheckKind::D, &data.rules.maintenance),
        turns_left: listing.until_turn + 1 - turn,
        bought: dates(false),
        leased: dates(true),
    }
}

/// Searches the used aircraft on offer in the current month.
///
/// # Arguments
/// * `filter` - What to look for.
/// * `sort` - Order of the results; equals are in ID order.
/// * `limit` - Most aircraft to return.
pub fn used_market(
    world: &World,
    data: &GameData,
    filter: &UsedMarketFilter,
    sort: UsedMarketSort,
    limit: usize,
) -> UsedMarketPage {
    let mut listings: Vec<UsedListing> = data
        .aircraft_types
        .iter()
        .filter(|t| filter.matches_type(t))
        .flat_map(|t| listings_of(world, data, t))
        .filter(|l| filter.matches(l))
        .collect();
    match sort {
        UsedMarketSort::Price => listings.sort_by_key(|l| (l.price_cents, l.id)),
        UsedMarketSort::Rent => listings.sort_by_key(|l| (l.rent_cents_per_month, l.id)),
        UsedMarketSort::Age => listings.sort_by_key(|l| (l.age_months, l.id)),
        UsedMarketSort::NextCheck => listings.sort_by_key(|l| (Reverse(next_check_in_turns(l)), l.id)),
    }
    let turn = world.date.turn_index();
    UsedMarketPage {
        total: listings.len() as u32,
        listings: listings
            .iter()
            .take(limit)
            .map(|l| listing_view(l, turn, data))
            .collect(),
    }
}
