//! Integration tests of the used aircraft market on the real base data.
//!
//! * The stock: always something for every type and age, stable for as long as
//!   an aircraft is on offer, partly new every month.
//! * Filters and sorting.
//! * Buying and leasing a listed aircraft: price, first checks, and that it
//!   leaves the market.

// Shared helpers outside #[test] functions also panic on bad test fixtures.
#![allow(clippy::unwrap_used)]

use std::sync::OnceLock;

use sim_core::cabin::Retrofits;
use sim_core::command::{Command, CommandError, used_age_range};
use sim_core::finance::lease_rent_at_age_cents;
use sim_core::game_data::{DataSources, GameData};
use sim_core::query;
use sim_core::report::TurnEvent;
use sim_core::scenario::{PLAYER, Scenario, StartChoices};
use sim_core::session::{Session, SessionError};
use sim_core::turn::NoAi;
use sim_core::used_market::{
    UsedListingId, UsedListingView, UsedMarketFilter, UsedMarketSort, find_listing, used_market,
};
use sim_core::world::{AircraftStatus, Ownership, RouteAssignment, World};

const SOURCES: DataSources<'static> = DataSources {
    airports_csv: include_str!("../../../data/airports.csv"),
    cities_csv: include_str!("../../../data/cities.csv"),
    aircraft_types_csv: include_str!("../../../data/aircraft_types.csv"),
    seasonality_csv: include_str!("../../../data/seasonality.csv"),
    rules_toml: include_str!("../../../data/rules.toml"),
};
const SANDBOX_TOML: &str = include_str!("../../../data/scenarios/sandbox_start.toml");

fn data() -> &'static GameData {
    static DATA: OnceLock<GameData> = OnceLock::new();
    DATA.get_or_init(|| GameData::load(&SOURCES).unwrap())
}

/// An airline with cash and no aircraft.
fn sandbox(seed: u64) -> World {
    let choices = StartChoices {
        ai_airlines: Some(0),
        ..StartChoices::default()
    };
    let scenario = Scenario::from_toml("sandbox_start", SANDBOX_TOML).unwrap();
    scenario.build_world_with(data(), seed, &choices).unwrap()
}

fn search(world: &World, filter: &UsedMarketFilter, sort: UsedMarketSort) -> Vec<UsedListingView> {
    used_market(world, data(), filter, sort, usize::MAX).listings
}

fn everything(world: &World) -> Vec<UsedListingView> {
    search(world, &UsedMarketFilter::default(), UsedMarketSort::Price)
}

fn ids(listings: &[UsedListingView]) -> Vec<UsedListingId> {
    listings.iter().map(|l| l.id).collect()
}

fn of_type(code: &str) -> UsedMarketFilter {
    UsedMarketFilter {
        aircraft_type: Some(data().aircraft_type_id(code).unwrap()),
        ..UsedMarketFilter::default()
    }
}

#[test]
fn every_type_and_age_is_on_offer_with_plausible_terms() {
    let data = data();
    let maintenance = &data.rules.maintenance;
    let world = sandbox(7);
    let all = everything(&world);
    for t in &data.aircraft_types {
        let (min_years, max_years) = used_age_range(t, data);
        for age_years in min_years..=max_years {
            let count = all
                .iter()
                .filter(|l| l.id.aircraft_type == t.id && l.id.age_years == age_years)
                .count();
            assert_eq!(count as u32, data.rules.used_market.listings_per_age_year);
        }
    }
    for l in &all {
        let t = data.aircraft_type(l.id.aircraft_type);
        assert_eq!(l.age_months / 12, l.id.age_years);
        assert!(l.price_cents > 0 && l.price_cents <= t.list_price_cents);
        assert!(l.rent_cents_per_month > 0 && l.rent_cents_per_month <= t.dry_lease_cents_per_month);
        assert!((1..=maintenance.d_check_interval_turns).contains(&l.d_check_in_turns));
        assert!(l.c_check_in_turns >= 1 && l.c_check_in_turns != l.d_check_in_turns);
        assert!((1..=data.rules.used_market.listing_turns).contains(&l.turns_left));
        if l.age_months < maintenance.d_check_interval_turns {
            // Never had a D check: it is due at a known age.
            assert_eq!(l.d_check_in_turns, maintenance.d_check_interval_turns - l.age_months);
        }
    }
    // The checks are spread, so there is a choice of early and late ones.
    let old: Vec<_> = search(&world, &of_type("A320"), UsedMarketSort::NextCheck);
    assert!(old[0].d_check_in_turns.min(old[0].c_check_in_turns) >= 18);
    let last = old.last().unwrap();
    assert!(last.d_check_in_turns.min(last.c_check_in_turns) <= 6);
}

#[test]
fn a_due_d_check_makes_an_old_aircraft_cheaper() {
    let world = sandbox(7);
    let differences = |is_due: bool| {
        let picked: Vec<f64> = everything(&world)
            .iter()
            .filter(|l| l.age_months >= 20 * 12)
            .filter(|l| {
                if is_due {
                    l.d_check_in_turns <= 12
                } else {
                    l.d_check_in_turns >= 84
                }
            })
            .map(|l| f64::from(l.price_difference_bp))
            .collect();
        picked.iter().sum::<f64>() / picked.len() as f64
    };
    assert!(differences(true) + 300.0 < differences(false));
}

#[test]
fn the_stock_follows_the_seed_and_changes_over_gradually() {
    let data = data();
    let world = sandbox(7);
    let all = everything(&world);
    assert_eq!(all, everything(&world));
    assert_ne!(all, everything(&sandbox(8)));

    let mut session = Session::new(world, PLAYER, Vec::new());
    session.end_turn(data, &NoAi, &mut |_| {});
    let next = everything(session.world());
    assert_eq!(next.len(), all.len());
    let mut kept = 0;
    for before in &all {
        let after = next.iter().find(|l| l.id == before.id);
        assert_eq!(after.is_some(), before.turns_left > 1);
        if let Some(after) = after {
            kept += 1;
            assert_eq!(after.turns_left, before.turns_left - 1);
            assert_eq!(
                (after.price_cents, after.age_months, after.d_check_in_turns),
                (before.price_cents, before.age_months, before.d_check_in_turns)
            );
        }
    }
    let share = f64::from(kept) / all.len() as f64;
    assert!((0.75..0.92).contains(&share), "{share}");
}

#[test]
fn filters_and_sorting_narrow_the_stock() {
    let data = data();
    let world = sandbox(7);
    let filter = UsedMarketFilter {
        manufacturer: Some("Airbus".into()),
        aircraft_type: None,
        min_seats: Some(180),
        min_range_km: Some(6000),
        max_age_years: Some(12),
        max_price_cents: Some(9_000_000_000),
        max_rent_cents: Some(30_000_000),
        min_check_in_turns: Some(6),
    };
    let matches = |l: &UsedListingView| {
        let t = data.aircraft_type(l.id.aircraft_type);
        t.manufacturer == "Airbus"
            && t.seats_max >= 180
            && t.range_km >= 6000
            && l.age_months <= 144
            && l.price_cents <= 9_000_000_000
            && l.rent_cents_per_month <= 30_000_000
            && l.c_check_in_turns.min(l.d_check_in_turns) >= 6
    };
    let found = search(&world, &filter, UsedMarketSort::Age);
    assert!(!found.is_empty());
    assert!(found.iter().all(matches));
    assert_eq!(found.len(), everything(&world).iter().filter(|l| matches(l)).count());
    assert!(found.is_sorted_by_key(|l| l.age_months));
    assert!(search(&world, &filter, UsedMarketSort::Price).is_sorted_by_key(|l| l.price_cents));
    assert!(search(&world, &filter, UsedMarketSort::Rent).is_sorted_by_key(|l| l.rent_cents_per_month));

    let page = used_market(&world, data, &filter, UsedMarketSort::Age, 2);
    assert_eq!(page.total as usize, found.len());
    assert_eq!(page.listings, found[..2]);
}

#[test]
fn a_bought_aircraft_has_the_listed_terms_and_leaves_the_market() {
    let data = data();
    let mut session = Session::new(sandbox(7), PLAYER, Vec::new());
    let listing = search(session.world(), &of_type("A320"), UsedMarketSort::Price)
        .into_iter()
        .find(|l| l.turns_left >= 3)
        .unwrap();
    let buy = Command::BuyUsedAircraft {
        airline: PLAYER,
        listing: listing.id,
        cabin: None,
        retrofits: Retrofits::default(),
    };
    let cash = session.world().airlines[0].cash_cents;
    let id = session.submit(data, buy.clone()).unwrap().new_aircraft.unwrap();
    let aircraft = &session.preview().aircraft[id.index()];
    assert_eq!(aircraft.age_months, listing.age_months);
    assert_eq!(
        aircraft.ownership,
        Ownership::Owned {
            book_value_cents: listing.price_cents
        }
    );
    assert_eq!(aircraft.next_c_check_turn, listing.bought.c_check.turn_index());
    assert_eq!(aircraft.next_d_check_turn, listing.bought.d_check.turn_index());
    assert_eq!(
        aircraft.status,
        AircraftStatus::OnOrder {
            delivery_turn: listing.bought.delivery.turn_index(),
            balance_due_cents: listing.price_cents - listing.deposit_cents
        }
    );
    assert_eq!(session.preview().airlines[0].cash_cents, cash - listing.deposit_cents);

    // Gone at once, back after an undo, gone for good once the month ends.
    assert!(!ids(&everything(session.preview())).contains(&listing.id));
    let error = session.submit(data, buy.clone()).unwrap_err();
    assert_eq!(error, SessionError::Command(CommandError::ListingGone(listing.id)));
    session.undo(data);
    assert!(ids(&everything(session.preview())).contains(&listing.id));
    session.redo(data).unwrap();
    session.end_turn(data, &NoAi, &mut |_| {});
    assert!(find_listing(session.world(), data, listing.id).is_none());
    assert_eq!(session.world().used_aircraft_taken, [listing.id]);

    // Its place is filled again when its listing would have ended.
    for _ in 1..listing.turns_left {
        session.end_turn(data, &NoAi, &mut |_| {});
    }
    assert!(session.world().used_aircraft_taken.is_empty());
    let next = UsedListingId {
        number: listing.id.number + 1,
        ..listing.id
    };
    assert!(find_listing(session.world(), data, next).is_some());
    assert!(find_listing(session.world(), data, listing.id).is_none());
}

#[test]
fn a_leased_aircraft_pays_the_listed_rent() {
    let data = data();
    let mut session = Session::new(sandbox(7), PLAYER, Vec::new());
    let listing = search(session.world(), &of_type("B738"), UsedMarketSort::Rent).remove(0);
    let lease = |term_turns| Command::LeaseUsedAircraft {
        airline: PLAYER,
        listing: listing.id,
        term_turns,
        cabin: None,
        retrofits: Retrofits::default(),
    };
    let min_turns = data.rules.fleet.dry_lease_min_term_turns;
    assert_eq!(
        session.submit(data, lease(min_turns - 1)).unwrap_err(),
        SessionError::Command(CommandError::LeaseTooShort { min_turns })
    );
    let id = session.submit(data, lease(min_turns)).unwrap().new_aircraft.unwrap();
    let aircraft = &session.preview().aircraft[id.index()];
    let delivery_turn = listing.leased.delivery.turn_index();
    assert_eq!(
        aircraft.ownership,
        Ownership::DryLease {
            rent_cents_per_month: listing.rent_cents_per_month,
            lease_end_turn: delivery_turn + min_turns - 1
        }
    );
    assert_eq!(aircraft.next_c_check_turn, listing.leased.c_check.turn_index());
    assert_eq!(aircraft.next_d_check_turn, listing.leased.d_check.turn_index());
    let t = data.aircraft_type(listing.id.aircraft_type);
    let average = lease_rent_at_age_cents(t, listing.age_months, &data.rules);
    assert!((listing.rent_cents_per_month as f64 / average as f64 - 1.0).abs() < 0.25);
    assert!(find_listing(session.preview(), data, listing.id).is_none());
}

#[test]
fn a_leased_used_aircraft_flies_in_the_month_it_is_leased() {
    let data = data();
    let mut session = Session::new(sandbox(7), PLAYER, Vec::new());
    let listing = search(session.world(), &of_type("A320"), UsedMarketSort::Rent).remove(0);
    assert_eq!(listing.leased.delivery, session.world().date);
    let lease = Command::LeaseUsedAircraft {
        airline: PLAYER,
        listing: listing.id,
        term_turns: data.rules.fleet.dry_lease_min_term_turns,
        cabin: None,
        retrofits: Retrofits::default(),
    };
    let id = session.submit(data, lease).unwrap().new_aircraft.unwrap();

    let home = session.world().airlines[0].home_base;
    let destination = ["FRA", "MAD"]
        .map(|code| data.airport_id(code).unwrap())
        .into_iter()
        .find(|&airport| airport != home)
        .unwrap();
    let config = session.preview().aircraft[id.index()].config();
    let open = Command::OpenRoute {
        airline: PLAYER,
        stops: vec![home, destination],
        assignments: vec![RouteAssignment::new(config, 7)],
        fare_levels_bp: None,
        service_preset: None,
    };
    session.submit(data, open).unwrap();
    let report = session.end_turn(data, &NoAi, &mut |_| {}).clone();
    assert!(report.events.contains(&TurnEvent::AircraftDelivered { aircraft: id }));
    let ledger = &report.airlines[0].ledger;
    assert!(ledger.ticket_revenue_cents > 0);
    assert_eq!(ledger.aircraft_rent_cents, listing.rent_cents_per_month);
}

#[test]
fn the_catalog_dates_a_new_aircraft_like_an_order() {
    let data = data();
    let mut session = Session::new(sandbox(7), PLAYER, Vec::new());
    session.end_turn(data, &NoAi, &mut |_| {});
    let turn = session.world().date.turn_index();
    let catalog = query::aircraft_catalog(data, &session.world().airlines[0].service_defaults, turn);
    let order = Command::LeaseAircraft {
        airline: PLAYER,
        aircraft_type: data.aircraft_type_id("A20N").unwrap(),
        term_turns: data.rules.fleet.dry_lease_min_term_turns,
        age_years: 0,
        cabin: None,
        retrofits: Retrofits::default(),
    };
    let id = session.submit(data, order).unwrap().new_aircraft.unwrap();
    let aircraft = &session.preview().aircraft[id.index()];
    let dates = catalog.new_dates;
    assert_eq!(
        aircraft.status,
        AircraftStatus::OnOrder {
            delivery_turn: dates.delivery.turn_index(),
            balance_due_cents: 0
        }
    );
    assert_eq!(aircraft.next_c_check_turn, dates.c_check.turn_index());
    assert_eq!(aircraft.next_d_check_turn, dates.d_check.turn_index());
}

#[test]
fn an_unknown_listing_is_refused() {
    let data = data();
    let world = sandbox(7);
    let real = everything(&world)[0].id;
    for id in [
        UsedListingId {
            number: real.number + 1,
            ..real
        },
        UsedListingId {
            place: data.rules.used_market.listings_per_age_year,
            ..real
        },
        UsedListingId { age_years: 0, ..real },
        UsedListingId {
            aircraft_type: sim_core::ids::AircraftTypeId(u32::MAX),
            ..real
        },
    ] {
        assert!(find_listing(&world, data, id).is_none(), "{id:?}");
    }
}
