//! The monthly decisions of an AI airline (stage 2 of the turn).
//!
//! An AI airline looks only at the world at the start of the turn and at
//! last month's report, as the player does. In order, it:
//!
//! 1. borrows when cash is below its reserve, or repays debt well above it;
//! 2. closes at most one route that has lost money for long enough;
//! 3. moves each route's fares and weekly round trips with its load factor;
//! 4. leases an aircraft when its network is full and busy;
//! 5. every few months, opens a route with its idle aircraft.
//!
//! Every decision is a [`Command`] that the turn validates like a player's.

use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;
use sim_core::cabin::{AircraftConfig, Retrofits, preset_layout, suggested_preset};
use sim_core::command::{Command, CommandError, credit_limit_cents, validate};
use sim_core::game_data::GameData;
use sim_core::ids::{AircraftTypeId, AirlineId, RouteId};
use sim_core::report::{RouteReport, TurnReport};
use sim_core::rng::below;
use sim_core::turn::AirlineAi;
use sim_core::world::{Airline, RouteAssignment, World};

use crate::network::{destinations, size_route};
use crate::profile::{AiConfig, AiProfile};

/// Destinations tried when an airline looks for a new route.
const EXPANSION_CANDIDATES: usize = 12;

/// The AI that runs every AI airline, each by its profile.
#[derive(Debug, Clone)]
pub struct RivalAi {
    config: AiConfig,
}

impl RivalAi {
    /// An AI using these profiles.
    pub fn new(config: AiConfig) -> RivalAi {
        RivalAi { config }
    }

    /// The profiles.
    pub fn config(&self) -> &AiConfig {
        &self.config
    }
}

impl AirlineAi for RivalAi {
    fn decide(
        &self,
        world: &World,
        data: &GameData,
        airline: AirlineId,
        last_report: Option<&TurnReport>,
        rng: &mut ChaCha8Rng,
    ) -> Vec<Command> {
        let Some(a) = world.airline(airline) else {
            return Vec::new();
        };
        let Some(p) = a.ai_profile.as_deref().and_then(|k| self.config.profile(k)) else {
            return Vec::new();
        };
        let Some(report) = last_report else {
            // Nothing to react to before the first month.
            return Vec::new();
        };
        let mut plan = Plan {
            world,
            data,
            airline: a,
            p,
            report,
            commands: Vec::new(),
        };
        plan.finance();
        let wants_aircraft = plan.routes();
        plan.fleet(wants_aircraft, rng);
        plan.expand();
        plan.commands
    }
}

struct Plan<'a> {
    world: &'a World,
    data: &'a GameData,
    airline: &'a Airline,
    p: &'a AiProfile,
    report: &'a TurnReport,
    commands: Vec<Command>,
}

impl Plan<'_> {
    /// Cash costs of last month. Unit: cents.
    fn monthly_costs(&self) -> i64 {
        self.report
            .airlines
            .get(self.airline.id.index())
            .map_or(0, |r| r.ledger.cash_costs())
    }

    fn reserve_cents(&self) -> i64 {
        self.monthly_costs() * i64::from(self.p.cash_reserve_months)
    }

    /// Last month's load factor over the whole airline. Unit: basis points.
    fn load_factor_bp(&self) -> u32 {
        self.report
            .airlines
            .get(self.airline.id.index())
            .map_or(0, |r| r.load_factor_bp)
    }

    fn finance(&mut self) {
        let a = self.airline;
        let reserve = self.reserve_cents();
        if a.cash_cents < reserve {
            let room = credit_limit_cents(self.world, self.data, a.id) - a.debt_cents;
            let amount = (reserve - a.cash_cents).min(room);
            if amount > 0 {
                self.commands.push(Command::Borrow {
                    airline: a.id,
                    amount_cents: amount,
                });
            }
        } else if a.debt_cents > 0 && a.cash_cents > 2 * reserve {
            let amount = (a.cash_cents - 2 * reserve).min(a.debt_cents);
            if amount > 0 {
                self.commands.push(Command::Repay {
                    airline: a.id,
                    amount_cents: amount,
                });
            }
        }
    }

    /// Fares, frequencies and closures. Returns whether a busy route wanted
    /// more round trips than the fleet may have room for.
    fn routes(&mut self) -> bool {
        let p = self.p;
        let reports: BTreeMap<RouteId, &RouteReport> = self
            .report
            .routes
            .iter()
            .filter(|r| r.airline == self.airline.id)
            .map(|r| (r.route, r))
            .collect();
        let mut closed = false;
        let mut wants_aircraft = false;
        for route in self.world.open_routes(self.airline.id) {
            let Some(r) = reports.get(&route.id) else {
                continue;
            };
            // Wait for the ramp-up before judging a route.
            if route.months_operated < 2 {
                continue;
            }
            let lf = r.load_factor_bp();
            let revenue = r.ledger.revenue();
            let margin_bp = if revenue > 0 {
                (r.ledger.profit() * 10000 / revenue) as i32
            } else {
                i32::MIN
            };
            if !closed && route.months_operated >= p.close_after_months && margin_bp < p.close_below_margin_bp {
                self.commands.push(Command::CloseRoute { route: route.id });
                closed = true;
                continue;
            }
            let level = route.fare_levels_bp[3];
            let [low, high] = p.fare_band_bp;
            let new_level = if lf > p.raise_fare_above_lf_bp {
                level.saturating_add(p.fare_step_bp).min(high)
            } else if lf < p.cut_fare_below_lf_bp {
                level.saturating_sub(p.fare_step_bp).max(low)
            } else {
                level
            };
            if new_level != level {
                self.commands.push(Command::SetFareLevels {
                    route: route.id,
                    fare_levels_bp: [new_level; 4],
                });
            }
            let [fewest, most] = p.weekly_round_trips;
            let mut assignments = route.assignments.clone();
            let Some(first) = assignments.first_mut() else {
                continue;
            };
            let total = route.weekly_round_trips();
            if lf > p.add_trip_above_lf_bp && margin_bp > 0 && total < u32::from(most) {
                first.weekly_round_trips += 1;
                wants_aircraft = true;
            } else if lf < p.drop_trip_below_lf_bp && total > u32::from(fewest) && first.weekly_round_trips > 1 {
                first.weekly_round_trips -= 1;
            } else {
                continue;
            }
            self.commands.push(Command::SetRouteFleet {
                route: route.id,
                assignments,
            });
        }
        wants_aircraft
    }

    /// Aircraft that flew nothing last month and can fly now, by configuration.
    fn idle(&self) -> Vec<(AircraftConfig, f64)> {
        let mut idle: Vec<(AircraftConfig, f64)> = Vec::new();
        for a in self.world.available_aircraft(self.airline.id) {
            if !a.rotation.is_empty() {
                continue;
            }
            match idle.iter_mut().find(|(c, _)| *c == a.config()) {
                Some((_, n)) => *n += 1.0,
                None => idle.push((a.config(), 1.0)),
            }
        }
        idle
    }

    /// Leases one aircraft when the airline is full and can afford it.
    fn fleet(&mut self, wants_aircraft: bool, rng: &mut ChaCha8Rng) {
        let busy = self.load_factor_bp() > self.p.grow_above_lf_bp;
        let has_idle = self.idle().iter().any(|(_, n)| *n >= 1.0);
        let affordable = self.airline.cash_cents > self.reserve_cents() * 3 / 2;
        if !(busy || wants_aircraft) || has_idle || !affordable {
            return;
        }
        let Some(type_id) = self.pick_type(rng) else {
            return;
        };
        let t = self.data.aircraft_type(type_id);
        let rules = &self.data.rules;
        // Same layout as the aircraft of this type already in the fleet, so
        // the new one joins their configuration.
        let cabin = self
            .world
            .aircraft
            .iter()
            .find(|a| a.airline == self.airline.id && a.aircraft_type == type_id && a.is_in_fleet())
            .map_or_else(
                || preset_layout(t, suggested_preset(t, &self.airline.service_defaults, rules), rules),
                |a| a.cabin,
            );
        let age_years = if t.in_production { 0 } else { t.used_min_age_years };
        self.commands.push(Command::LeaseAircraft {
            airline: self.airline.id,
            aircraft_type: type_id,
            term_turns: self.p.lease_term_turns.max(rules.fleet.dry_lease_min_term_turns),
            age_years,
            cabin: Some(cabin),
            retrofits: Retrofits::default(),
        });
    }

    /// A type from the profile's fleet, drawn by its share.
    fn pick_type(&self, rng: &mut ChaCha8Rng) -> Option<AircraftTypeId> {
        let total: u64 = self.p.fleet.iter().map(|f| (f.share * 1000.0).round() as u64).sum();
        let mut ticket = below(rng, total);
        for f in &self.p.fleet {
            let weight = (f.share * 1000.0).round() as u64;
            if ticket < weight {
                return self.data.aircraft_type_id(&f.aircraft_type);
            }
            ticket -= weight;
        }
        None
    }

    /// Every `expand_every_turns`, opens the best new route the idle
    /// aircraft (less one spare per configuration) can fly.
    fn expand(&mut self) {
        let id = self.airline.id;
        let turn = self.world.date.turn_index();
        if !(turn + id.0).is_multiple_of(self.p.expand_every_turns) {
            return;
        }
        let free: Vec<(AircraftConfig, f64)> = self
            .idle()
            .into_iter()
            .map(|(c, n)| (c, n - 1.0))
            .filter(|&(_, n)| n >= 0.5)
            .collect();
        if free.is_empty() {
            return;
        }
        let hub = self.airline.home_base;
        let candidates = destinations(self.world, self.data, id, hub, self.p);
        for destination in candidates.iter().take(EXPANSION_CANDIDATES) {
            let Some(plan) = size_route(self.data, destination, &free, self.p) else {
                continue;
            };
            let command = Command::OpenRoute {
                airline: id,
                stops: vec![hub, destination.airport],
                assignments: vec![RouteAssignment {
                    config: plan.config,
                    weekly_round_trips: plan.weekly_round_trips,
                }],
                fare_levels_bp: Some([self.p.fare_level_bp; 4]),
                service_preset: None,
            };
            match validate(self.world, self.data, &command) {
                Ok(_) => {
                    self.commands.push(command);
                    return;
                }
                Err(error) => self.ask_for_slots(&error),
            }
        }
    }

    /// Asks for the slots a rejected command lacked at the next season
    /// start, unless the airline already asked for some there.
    fn ask_for_slots(&mut self, error: &CommandError) {
        let &CommandError::NoSlots {
            airport,
            needed,
            held,
            free,
            ..
        } = error
        else {
            return;
        };
        let id = self.airline.id;
        let pending = self
            .world
            .slots
            .airport(airport)
            .and_then(|s| s.holding(id))
            .is_some_and(|h| h.requested_movements > 0);
        let asked_now = self
            .commands
            .iter()
            .any(|c| matches!(c, Command::RequestSlots { airport: a, .. } if *a == airport));
        if pending || asked_now {
            return;
        }
        self.commands.push(Command::RequestSlots {
            airline: id,
            airport,
            weekly_movements: needed.saturating_sub(held + free),
        });
    }
}
