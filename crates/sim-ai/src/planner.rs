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
//!
//! The player's VPs ([`sim_core::vp`]) run the same steps, each VP only for
//! its own system, with a profile built from `[vp]` for its skill
//! ([`AiConfig::vp_profile`]). A VP looks at only part of the routes each
//! month (its review share), moves each cabin's fare by a step instead of
//! setting one level for all, and leases the type the airline flies most.

use std::collections::BTreeMap;

use rand_chacha::ChaCha8Rng;
use sim_core::cabin::{AircraftConfig, Retrofits, preset_layout, suggested_preset};
use sim_core::command::{Command, CommandError, credit_limit_cents, validate};
use sim_core::game_data::GameData;
use sim_core::ids::{AircraftTypeId, AirlineId, RouteId};
use sim_core::report::{RouteReport, TurnReport};
use sim_core::revenue::DiscountMode;
use sim_core::rng::below;
use sim_core::turn::AirlineAi;
use sim_core::vp::VpRole;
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
            vp: None,
            commands: Vec::new(),
        };
        plan.finance();
        let wants_aircraft = plan.routes(rng);
        plan.fleet(wants_aircraft, rng);
        plan.expand();
        plan.commands.into_iter().map(|(_, c)| c).collect()
    }

    fn decide_vps(
        &self,
        world: &World,
        data: &GameData,
        airline: AirlineId,
        last_report: Option<&TurnReport>,
        rng: &mut ChaCha8Rng,
    ) -> Vec<(VpRole, Command)> {
        let (Some(a), Some(report)) = (world.airline(airline), last_report) else {
            return Vec::new();
        };
        let mut commands = Vec::new();
        // Each VP plans on its own, in role order, with its own skill.
        for vp in &a.vps {
            let Some(p) = self.config.vp_profile(vp.skill) else {
                continue;
            };
            let level = usize::from(vp.skill.clamp(1, 5) - 1);
            let mut plan = Plan {
                world,
                data,
                airline: a,
                p: &p,
                report,
                vp: Some(VpTurn {
                    role: vp.role,
                    review_share_bp: self.config.vp.review_share_bp[level],
                    candidates: self.config.vp.expansion_candidates[level],
                }),
                commands: Vec::new(),
            };
            match vp.role {
                VpRole::Finance => plan.finance(),
                VpRole::Pricing | VpRole::Network => {
                    plan.routes(rng);
                    if vp.role == VpRole::Network {
                        plan.expand();
                    }
                }
                VpRole::Fleet => {
                    let wants_aircraft = plan.full_routes();
                    plan.fleet(wants_aircraft, rng);
                }
            }
            commands.extend(plan.commands);
        }
        commands
    }
}

/// What a VP may do this turn.
struct VpTurn {
    role: VpRole,
    review_share_bp: u32,
    candidates: usize,
}

struct Plan<'a> {
    world: &'a World,
    data: &'a GameData,
    airline: &'a Airline,
    p: &'a AiProfile,
    report: &'a TurnReport,
    /// Set when a VP plans for the player's airline.
    vp: Option<VpTurn>,
    /// Each command with the system it belongs to.
    commands: Vec<(VpRole, Command)>,
}

impl<'a> Plan<'a> {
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
                self.push(
                    VpRole::Finance,
                    Command::Borrow {
                        airline: a.id,
                        amount_cents: amount,
                    },
                );
            }
        } else if a.debt_cents > 0 && a.cash_cents > 2 * reserve {
            let amount = (a.cash_cents - 2 * reserve).min(a.debt_cents);
            if amount > 0 {
                self.push(
                    VpRole::Finance,
                    Command::Repay {
                        airline: a.id,
                        amount_cents: amount,
                    },
                );
            }
        }
    }

    fn push(&mut self, role: VpRole, command: Command) {
        self.commands.push((role, command));
    }

    /// Whether this plan may act for a system: an AI airline runs every
    /// system, a VP only its own.
    fn runs(&self, role: VpRole) -> bool {
        self.vp.as_ref().is_none_or(|v| v.role == role)
    }

    /// Last month's reports of the airline's routes, by route.
    fn route_reports(&self) -> BTreeMap<RouteId, &'a RouteReport> {
        self.report
            .routes
            .iter()
            .filter(|r| r.airline == self.airline.id)
            .map(|r| (r.route, r))
            .collect()
    }

    /// Whether a busy, profitable route would take another round trip: what
    /// makes the airline want another aircraft.
    fn full_routes(&self) -> bool {
        let reports = self.route_reports();
        self.world.open_routes(self.airline.id).any(|route| {
            reports.get(&route.id).is_some_and(|r| {
                route.months_operated >= 2
                    && r.load_factor_bp() > self.p.add_trip_above_lf_bp
                    && r.ledger.profit() > 0
                    && route.weekly_round_trips() < u32::from(self.p.weekly_round_trips[1])
            })
        })
    }

    /// Fares, frequencies and closures. Returns whether a busy route wanted
    /// more round trips than the fleet may have room for.
    ///
    /// A VP looks at each route with its review share, drawn from `rng`;
    /// an AI airline looks at every route and draws nothing.
    fn routes(&mut self, rng: &mut ChaCha8Rng) -> bool {
        let p = self.p;
        let reports = self.route_reports();
        let review_share_bp = self.vp.as_ref().map(|v| v.review_share_bp);
        let (pricing, network) = (self.runs(VpRole::Pricing), self.runs(VpRole::Network));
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
            if let Some(share) = review_share_bp
                && below(rng, 10_000) >= u64::from(share)
            {
                continue;
            }
            let lf = r.load_factor_bp();
            let revenue = r.ledger.revenue();
            let margin_bp = if revenue > 0 {
                (r.ledger.profit() * 10000 / revenue) as i32
            } else {
                i32::MIN
            };
            if network
                && !closed
                && route.months_operated >= p.close_after_months
                && margin_bp < p.close_below_margin_bp
            {
                self.push(VpRole::Network, Command::CloseRoute { route: route.id });
                closed = true;
                continue;
            }
            // A pricing VP manages the discount seat share automatically.
            if pricing && self.vp.is_some() && route.discount_mode == DiscountMode::Manual {
                self.push(
                    VpRole::Pricing,
                    Command::SetDiscountMode {
                        route: route.id,
                        mode: DiscountMode::Auto,
                    },
                );
            }
            if pricing {
                let [low, high] = p.fare_band_bp;
                let step = |level: u16| {
                    if lf > p.raise_fare_above_lf_bp {
                        level.saturating_add(p.fare_step_bp).min(high)
                    } else if lf < p.cut_fare_below_lf_bp {
                        level.saturating_sub(p.fare_step_bp).max(low)
                    } else {
                        level
                    }
                };
                let levels = route.fare_levels_bp;
                // An AI airline sets one level for every cabin; a VP moves
                // each cabin from where the player left it.
                let new_levels = if self.vp.is_some() {
                    levels.map(step)
                } else {
                    [step(levels[3]); 4]
                };
                let changed = if self.vp.is_some() {
                    new_levels != levels
                } else {
                    new_levels[3] != levels[3]
                };
                if changed {
                    self.push(
                        VpRole::Pricing,
                        Command::SetFareLevels {
                            route: route.id,
                            fare_levels_bp: new_levels,
                        },
                    );
                }
            }
            if !network {
                continue;
            }
            // Seasonal schedules are the player's plan; the VP leaves them alone.
            if route.assignments.iter().any(|a| a.seasonal.is_some()) {
                continue;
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
            self.push(
                VpRole::Network,
                Command::SetRouteFleet {
                    route: route.id,
                    assignments,
                },
            );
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
        let picked = if self.vp.is_some() {
            self.most_flown_type()
        } else {
            self.pick_type(rng)
        };
        let Some(type_id) = picked else {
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
        let command = Command::LeaseAircraft {
            airline: self.airline.id,
            aircraft_type: type_id,
            term_turns: self.p.lease_term_turns.max(rules.fleet.dry_lease_min_term_turns),
            age_years,
            cabin: Some(cabin),
            retrofits: Retrofits::default(),
        };
        self.push(VpRole::Fleet, command);
    }

    /// The type with the most aircraft in the airline's fleet; the lowest
    /// type ID wins a tie.
    fn most_flown_type(&self) -> Option<AircraftTypeId> {
        let mut counts: BTreeMap<AircraftTypeId, u32> = BTreeMap::new();
        for a in self
            .world
            .aircraft
            .iter()
            .filter(|a| a.airline == self.airline.id && a.is_in_fleet())
        {
            *counts.entry(a.aircraft_type).or_default() += 1;
        }
        counts
            .into_iter()
            .max_by(|(a_id, a_n), (b_id, b_n)| a_n.cmp(b_n).then(b_id.cmp(a_id)))
            .map(|(id, _)| id)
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
        let take = self.vp.as_ref().map_or(EXPANSION_CANDIDATES, |v| v.candidates);
        for destination in candidates.iter().take(take) {
            let Some(plan) = size_route(self.data, destination, &free, self.p) else {
                continue;
            };
            let command = Command::OpenRoute {
                airline: id,
                stops: vec![hub, destination.airport],
                assignments: vec![RouteAssignment {
                    config: plan.config,
                    weekly_round_trips: plan.weekly_round_trips,
                    seasonal: None,
                    fare_factor_bp: None,
                }],
                fare_levels_bp: Some([self.p.fare_level_bp; 4]),
                service_preset: None,
            };
            match validate(self.world, self.data, &command) {
                Ok(_) => {
                    self.push(VpRole::Network, command);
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
            .any(|(_, c)| matches!(c, Command::RequestSlots { airport: a, .. } if *a == airport));
        if pending || asked_now {
            return;
        }
        self.push(
            VpRole::Network,
            Command::RequestSlots {
                airline: id,
                airport,
                weekly_movements: needed.saturating_sub(held + free),
            },
        );
    }
}
