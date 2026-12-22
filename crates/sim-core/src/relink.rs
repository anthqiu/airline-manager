//! Re-links a saved game to the current city list.
//!
//! [`CityId`] and [`MarketId`] are positions in lists built from the base
//! data, so they shift whenever `cities.csv` gains, loses or renames a city.
//! A save therefore records the code of every city it was played with, and
//! [`relink_cities`] translates its IDs when it is loaded. Airport IDs are not
//! translated: route stops and properties keep them, and a route's cities
//! follow from its airports.

use crate::command::Command;
use crate::game_data::GameData;
use crate::ids::{AirportId, CityId, MarketId};
use crate::report::{TurnEvent, TurnReport};

use crate::world::World;

/// Market of a report entry whose city pair is no market in the current data.
const NO_MARKET: MarketId = MarketId(u32::MAX);

/// Translates every city and market ID of a saved game to the current data.
///
/// A saved city becomes the current city with its code; if there is none,
/// the city now served by the airport with that code. Awareness and naming
/// rights in a city that cannot be found are dropped, as are duplicates when
/// two saved cities became one. Nothing changes if the data is the same as
/// when the game was saved.
///
/// # Arguments
/// * `saved_codes` - [`City::code`](crate::city::City::code) of every city at
///   the time of saving, indexed by the IDs in the save.
///
/// # Returns
/// The pending commands with translated IDs. One whose city is gone is kept
/// with an ID that no city has, so that applying it fails.
pub fn relink_cities(
    world: &mut World,
    reports: &mut [TurnReport],
    pending: &[Command],
    saved_codes: &[String],
    data: &GameData,
) -> Vec<Command> {
    let current: Vec<Option<CityId>> = saved_codes
        .iter()
        .map(|code| {
            let by_code = data.cities.iter().find(|c| c.code == *code).map(|c| c.id);
            by_code.or_else(|| data.airport_id(code).and_then(|a| data.airport_city[a.index()]))
        })
        .collect();
    let relink = |city: CityId| current.get(city.index()).copied().flatten();
    let relink_or_unknown = |city: &mut CityId| *city = relink(*city).unwrap_or(CityId(u32::MAX));

    for route in &mut world.routes {
        for (city, stop) in route.stop_cities.iter_mut().zip(&route.stops) {
            if let Some(now) = data.airport_city.get(stop.index()).copied().flatten() {
                *city = now;
            }
        }
    }
    for airline in &mut world.airlines {
        airline.awareness.retain_mut(|x| match relink(x.city) {
            Some(city) => {
                x.city = city;
                true
            }
            None => false,
        });
        // Highest level first within a city, so that it is the one kept.
        airline
            .awareness
            .sort_by_key(|x| (x.city, std::cmp::Reverse(x.level_bp)));
        airline.awareness.dedup_by_key(|x| x.city);

        airline.naming_rights.retain_mut(|x| match relink(x.city) {
            Some(city) => {
                x.city = city;
                true
            }
            None => false,
        });
        let mut seen = std::collections::BTreeSet::new();
        airline.naming_rights.retain(|x| seen.insert(x.city));
    }

    let market = |from: AirportId, to: AirportId| {
        let city = |a: AirportId| data.airport_city.get(a.index()).copied().flatten();
        city(from)
            .zip(city(to))
            .and_then(|(a, b)| data.market_id(a, b))
            .unwrap_or(NO_MARKET)
    };
    let relink_command = |command: &mut Command| {
        if let Command::BuyNamingRights { city, .. } | Command::EndNamingRights { city, .. } = command {
            relink_or_unknown(city);
        }
    };
    for report in reports {
        for route in &mut report.routes {
            for m in &mut route.markets {
                let stops = (
                    route.stops.get(usize::from(m.from_stop)),
                    route.stops.get(usize::from(m.to_stop)),
                );
                if let (Some(&from), Some(&to)) = stops {
                    m.market = market(from, to);
                }
            }
        }
        for c in &mut report.connections {
            c.market = market(c.origin, c.destination);
        }
        for event in &mut report.events {
            if let TurnEvent::NamingRightsEnded { city, .. } = event {
                relink_or_unknown(city);
            }
        }
        for action in &mut report.vp_actions {
            relink_command(&mut action.command);
        }
    }
    let mut pending = pending.to_vec();
    pending.iter_mut().for_each(relink_command);
    pending
}
