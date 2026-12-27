//! The monthly decisions of an AI airline (stage 2 of the turn).
//!
//! An AI airline looks only at the world at the start of the turn and at
//! last month's report, as the player does. In order, it:
//!
//! 1. borrows when cash is below its reserve, or repays debt well above it;
//! 2. closes at most one route that has lost money for long enough;
//! 3. moves each route's fares and weekly round trips with its load factor;
//! 4. leases an aircraft when its network is full and busy;
//! 5. every few months, opens a route with its idle aircraft;
//! 6. builds airport property and sponsors a stadium where its traffic
//!    justifies it (`[business]`), and sells property it no longer uses.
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
use sim_core::command::{Command, CommandError, aircraft_fare_factor_band, credit_limit_cents, validate};
use sim_core::game_data::GameData;
use sim_core::ids::AircraftId;
use sim_core::ids::{AircraftTypeId, AirlineId, RouteId};
use sim_core::outlook::demand_outlook;
use sim_core::property::{self, PropertyKind};
use sim_core::report::FareGroupReport;
use sim_core::report::{RouteReport, TurnReport};
use sim_core::revenue::DiscountMode;
use sim_core::rng::below;
use sim_core::schedule::segment_block_minutes;
use sim_core::slots::{SeasonKind, season_of};
use sim_core::turn::AirlineAi;
use sim_core::vp::VpRole;
use sim_core::world::{AircraftStatus, Airline, Route, RouteAssignment, SeasonalTrips, World};

use crate::network::{destinations, size_route};
use crate::profile::{AiConfig, AiProfile, BusinessConfig};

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
            business: &self.config.business,
            vp: None,
            commands: Vec::new(),
        };
        plan.finance();
        let wants_aircraft = plan.routes(rng);
        plan.fleet(wants_aircraft, rng);
        plan.expand();
        plan.business(rng);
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
                business: &self.config.business,
                vp: Some(VpTurn {
                    role: vp.role,
                    review_share_bp: self.config.vp.review_share_bp[level],
                    candidates: self.config.vp.expansion_candidates[level],
                    seasonal_split_min: self.config.vp.seasonal_split_min,
                    store_below_outlook: self.config.vp.store_below_outlook,
                    fast_min_saving: self.config.vp.fast_min_saving,
                    fast_fare_per_hour: self.config.vp.fast_fare_per_hour,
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
                VpRole::AirportBusiness => plan.business(rng),
            }
            commands.extend(plan.commands);
        }
        keep_fare_factors(&mut commands);
        commands
    }
}

/// What a VP may do this turn.
struct VpTurn {
    role: VpRole,
    review_share_bp: u32,
    candidates: usize,
    seasonal_split_min: f64,
    store_below_outlook: f64,
    fast_min_saving: f64,
    fast_fare_per_hour: f64,
}

struct Plan<'a> {
    world: &'a World,
    data: &'a GameData,
    airline: &'a Airline,
    p: &'a AiProfile,
    report: &'a TurnReport,
    business: &'a BusinessConfig,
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

    /// Airport property and stadium naming rights: sells property where the
    /// airline no longer flies (and lounges that lost their guests), then
    /// builds at most one property and sponsors at most one stadium when
    /// last month's traffic justifies it and the cash stays above the reserve.
    ///
    /// A VP looks at each airport with its review share, drawn from `rng`;
    /// an AI airline looks at every airport and draws nothing.
    fn business(&mut self, rng: &mut ChaCha8Rng) {
        if !self.runs(VpRole::AirportBusiness) {
            return;
        }
        let (world, data, a, b) = (self.world, self.data, self.airline, self.business);
        let rules = &data.rules;
        let turn = world.date.turn_index();
        let traffic = property::traffic_of(Some(self.report), a.id);
        for p in &a.properties {
            let seen = traffic.get(&p.airport).copied().unwrap_or_default();
            let unserved = !property::serves_airport(world, a.id, p.airport);
            let idle_lounge =
                p.kind == PropertyKind::Lounge && p.opens_turn < turn && seen.premium < b.sell_lounge_below_premium;
            if unserved || idle_lounge {
                self.push(
                    VpRole::AirportBusiness,
                    Command::SellProperty {
                        airline: a.id,
                        airport: p.airport,
                        property: p.kind,
                    },
                );
            }
        }
        let mut cash = a.cash_cents - self.reserve_cents();
        let review_share_bp = self.vp.as_ref().map(|v| v.review_share_bp);
        let mut busiest: Vec<_> = traffic.iter().map(|(&airport, &t)| (airport, t)).collect();
        busiest.sort_by(|x, y| y.1.departing.cmp(&x.1.departing).then(x.0.cmp(&y.0)));
        'airports: for (airport, seen) in busiest {
            if !property::serves_airport(world, a.id, airport) {
                continue;
            }
            if let Some(share) = review_share_bp
                && below(rng, 10_000) >= u64::from(share)
            {
                continue;
            }
            let info = data.airport(airport);
            let city = data.airport_city[airport.index()].map(|c| data.city(c));
            for kind in PropertyKind::ALL {
                if a.properties.iter().any(|p| p.airport == airport && p.kind == kind) {
                    continue;
                }
                let cost = property::build_cost_cents(kind, info, rules);
                if cost > cash {
                    continue;
                }
                let worth = match kind {
                    PropertyKind::Lounge => seen.premium >= b.lounge_min_premium,
                    PropertyKind::Hotel | PropertyKind::Retail => {
                        let (revenue, costs) = property::estimate_month(kind, info, city, seen, rules);
                        let net = revenue - costs;
                        (kind == PropertyKind::Retail || a.is_hub(airport))
                            && net > 0
                            && cost <= net * 12 * i64::from(b.payback_years)
                    }
                };
                if worth {
                    self.push(
                        VpRole::AirportBusiness,
                        Command::BuildProperty {
                            airline: a.id,
                            airport,
                            property: kind,
                        },
                    );
                    cash -= cost;
                    break 'airports;
                }
            }
        }
        // Stadiums in the home base and hub cities, busiest first.
        let revenue = self.report.airlines.get(a.id.index()).map_or(0, |r| r.ledger.revenue());
        let mut cities: BTreeMap<sim_core::ids::CityId, u32> = std::iter::once(a.home_base)
            .chain(a.hubs.iter().copied())
            .filter_map(|airport| data.airport_city[airport.index()])
            .map(|c| (c, 0))
            .collect();
        for (&airport, t) in &traffic {
            if let Some(c) = data.airport_city[airport.index()]
                && let Some(n) = cities.get_mut(&c)
            {
                *n += t.departing;
            }
        }
        let mut ranked: Vec<_> = cities.into_iter().collect();
        ranked.sort_by(|x, y| y.1.cmp(&x.1).then(x.0.cmp(&y.0)));
        for (city, passengers) in ranked {
            let c = data.city(city);
            let fee = property::naming_fee_cents(c, rules);
            if passengers >= b.naming_min_passengers
                && property::has_stadium(c, rules)
                && property::naming_holder(world, city).is_none()
                && i128::from(fee) * 10_000 <= i128::from(revenue) * i128::from(b.naming_max_revenue_bp)
                && fee * 12 <= cash
            {
                self.push(
                    VpRole::AirportBusiness,
                    Command::BuyNamingRights { airline: a.id, city },
                );
                break;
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
                if self.vp.is_some() {
                    self.price_fast_configurations(route, r);
                }
            }
            if !network {
                continue;
            }
            if route.assignments.iter().any(|a| a.seasonal.is_some()) {
                // A network VP moves the current season's frequency; an AI
                // airline has no seasonal schedules.
                if self.vp.is_some()
                    && let Some((assignments, added)) = self.adjust_seasonal(route, lf, margin_bp)
                {
                    wants_aircraft |= added;
                    self.push(
                        VpRole::Network,
                        Command::SetRouteFleet {
                            route: route.id,
                            assignments,
                        },
                    );
                }
                continue;
            }
            if let Some(assignments) = self.seasonal_plan(route) {
                self.push(
                    VpRole::Network,
                    Command::SetRouteFleet {
                        route: route.id,
                        assignments,
                    },
                );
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
        if self.vp.is_some() {
            // Spare idle aircraft go into storage in a trough; when the
            // network wants more, a stored aircraft comes back before a new
            // one is leased.
            if has_idle {
                self.store_idle();
                return;
            }
            if (busy || wants_aircraft)
                && self.airline.cash_cents > self.reserve_cents()
                && let Some(aircraft) = self.stored_to_reactivate()
            {
                self.push(VpRole::Fleet, Command::ReactivateAircraft { aircraft });
                return;
            }
        }
        // An aircraft on its way will be idle when it arrives, and waiting for
        // it keeps a full airline from ordering another one every month.
        if !(busy || wants_aircraft) || has_idle || self.has_order() || !affordable {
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

    /// Whether an aircraft is on order and not delivered yet.
    fn has_order(&self) -> bool {
        let turn = self.world.date.turn_index();
        self.world.aircraft.iter().any(|a| {
            a.airline == self.airline.id
                && matches!(a.status, AircraftStatus::OnOrder { delivery_turn, .. } if delivery_turn > turn)
        })
    }

    /// Whether the network's expected demand over the next three months is
    /// below `store_below_outlook` of the coming year's monthly average: a
    /// low season or a downturn ahead.
    fn demand_trough(&self) -> bool {
        let Some(vp) = self.vp.as_ref() else {
            return false;
        };
        let (mut soon, mut year, mut months) = (0.0, 0.0, 0usize);
        for route in self.world.open_routes(self.airline.id) {
            let outlook = demand_outlook(self.world, self.data, &route.stops);
            months = months.max(outlook.len());
            soon += outlook.iter().take(3).map(|m| f64::from(m.expected)).sum::<f64>();
            year += outlook.iter().map(|m| f64::from(m.expected)).sum::<f64>();
        }
        months >= 3 && year > 0.0 && soon / 3.0 < vp.store_below_outlook * year / months as f64
    }

    /// Stores one idle active aircraft when demand is in a trough, keeping
    /// one idle spare of each configuration.
    fn store_idle(&mut self) {
        let mut idle: BTreeMap<AircraftConfig, Vec<AircraftId>> = BTreeMap::new();
        for a in self.world.available_aircraft(self.airline.id) {
            if a.rotation.is_empty() && a.status == AircraftStatus::Active {
                idle.entry(a.config()).or_default().push(a.id);
            }
        }
        let Some(aircraft) = idle
            .values()
            .find(|ids| ids.len() >= 2)
            .and_then(|ids| ids.last().copied())
        else {
            return;
        };
        if self.demand_trough() {
            self.push(VpRole::Fleet, Command::StoreAircraft { aircraft });
        }
    }

    /// The stored aircraft to bring back first: of the most flown type if
    /// any, then the lowest ID.
    fn stored_to_reactivate(&self) -> Option<AircraftId> {
        let stored: Vec<_> = self
            .world
            .aircraft
            .iter()
            .filter(|a| {
                a.airline == self.airline.id && matches!(a.status, AircraftStatus::Stored { return_turn: None, .. })
            })
            .collect();
        let favourite = self.most_flown_type();
        stored
            .iter()
            .find(|a| Some(a.aircraft_type) == favourite)
            .or_else(|| stored.first())
            .map(|a| a.id)
    }

    /// Summer and winter frequencies for a route whose two seasons' expected
    /// demand differ by at least `seasonal_split_min` of their mean: each
    /// configuration keeps its current frequency in the current season and
    /// scales it by demand in the other.
    fn seasonal_plan(&self, route: &Route) -> Option<Vec<RouteAssignment>> {
        let vp = self.vp.as_ref()?;
        let outlook = demand_outlook(self.world, self.data, &route.stops);
        let (mut summer, mut winter) = ((0.0, 0u32), (0.0, 0u32));
        for month in &outlook {
            let side = match season_of(month.date, self.data).kind {
                SeasonKind::Summer => &mut summer,
                SeasonKind::Winter => &mut winter,
            };
            side.0 += f64::from(month.expected);
            side.1 += 1;
        }
        if summer.1 == 0 || winter.1 == 0 {
            return None;
        }
        let (s, w) = (summer.0 / f64::from(summer.1), winter.0 / f64::from(winter.1));
        let mean = (s + w) / 2.0;
        if mean <= 0.0 || (s - w).abs() / mean < vp.seasonal_split_min {
            return None;
        }
        let current = match season_of(self.world.date, self.data).kind {
            SeasonKind::Summer => s,
            SeasonKind::Winter => w,
        };
        let most = self.p.weekly_round_trips[1];
        let assignments: Vec<RouteAssignment> = route
            .assignments
            .iter()
            .map(|a| {
                let trips = f64::from(a.weekly_round_trips);
                let scaled = |demand: f64| ((trips * demand / current).round() as u16).clamp(1, most);
                RouteAssignment {
                    seasonal: Some(SeasonalTrips {
                        summer: scaled(s),
                        winter: scaled(w),
                    }),
                    ..*a
                }
            })
            .collect();
        assignments
            .iter()
            .any(|a| a.seasonal.is_some_and(|t| t.summer != t.winter))
            .then_some(assignments)
    }

    /// One more or one fewer round trip in the current season on a seasonal
    /// route, by its load factor and margin, as for a year-round route.
    ///
    /// # Returns
    /// The new assignments and whether a trip was added.
    fn adjust_seasonal(&self, route: &Route, lf: u32, margin_bp: i32) -> Option<(Vec<RouteAssignment>, bool)> {
        let p = self.p;
        let [fewest, most] = p.weekly_round_trips;
        let season = season_of(self.world.date, self.data).kind;
        let mut assignments = route.assignments.clone();
        let first = assignments.iter_mut().find(|a| a.seasonal.is_some())?;
        let mut trips = first.seasonal?;
        let now = trips.in_season(season);
        let total = route.weekly_round_trips();
        let (next, added) = if lf > p.add_trip_above_lf_bp && margin_bp > 0 && total < u32::from(most) {
            (now + 1, true)
        } else if lf < p.drop_trip_below_lf_bp && total > u32::from(fewest) && now > 1 {
            (now - 1, false)
        } else {
            return None;
        };
        match season {
            SeasonKind::Summer => trips.summer = next,
            SeasonKind::Winter => trips.winter = next,
        }
        first.seasonal = Some(trips);
        first.weekly_round_trips = next;
        Some((assignments, added))
    }

    /// Prices each configuration that flies the route at least
    /// `fast_min_saving` faster than the slowest one on its own: it starts
    /// at 1 + `fast_fare_per_hour` per hour saved one way, then moves by the
    /// fare step with its own load factor, like a route's fare level.
    fn price_fast_configurations(&mut self, route: &Route, report: &RouteReport) {
        let Some(vp) = self.vp.as_ref() else {
            return;
        };
        if route.assignments.len() < 2 {
            return;
        }
        let (fast_min_saving, fast_fare_per_hour) = (vp.fast_min_saving, vp.fast_fare_per_hour);
        let one_way = |a: &RouteAssignment| -> u32 {
            let t = self.data.aircraft_type(a.config.aircraft_type);
            (0..route.stops.len() - 1)
                .map(|s| segment_block_minutes(route, s, t, self.data))
                .sum()
        };
        let minutes: Vec<u32> = route.assignments.iter().map(one_way).collect();
        let slowest = minutes.iter().copied().max().unwrap_or(0);
        if slowest == 0 {
            return;
        }
        let (low, high) = aircraft_fare_factor_band(self.data);
        let p = self.p;
        for (a, &m) in route.assignments.iter().zip(&minutes) {
            let saved = slowest - m;
            if f64::from(saved) < fast_min_saving * f64::from(slowest) {
                continue;
            }
            let target = match a.fare_factor_bp {
                None => (10000.0 * (1.0 + fast_fare_per_hour * f64::from(saved) / 60.0)).round() as u16,
                Some(factor) => {
                    let group: Option<&FareGroupReport> =
                        report.fare_groups.iter().find(|g| g.fare_factor_bp == factor);
                    let Some(g) = group.filter(|g| g.seats > 0) else {
                        continue;
                    };
                    let lf = (u64::from(g.boarded) * 10000 / u64::from(g.seats)) as u32;
                    if lf > p.raise_fare_above_lf_bp {
                        factor.saturating_add(p.fare_step_bp)
                    } else if lf < p.cut_fare_below_lf_bp {
                        factor.saturating_sub(p.fare_step_bp)
                    } else {
                        factor
                    }
                }
            }
            .clamp(low, high);
            if Some(target) != a.fare_factor_bp {
                self.push(
                    VpRole::Pricing,
                    Command::SetFareFactor {
                        route: route.id,
                        config: a.config,
                        fare_factor_bp: Some(target),
                    },
                );
            }
        }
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

/// Carries the fare factors a pricing VP sets into the same month's
/// SetRouteFleet commands of a network VP, which were built from the
/// route as it was and would otherwise undo them.
fn keep_fare_factors(commands: &mut [(VpRole, Command)]) {
    let factors: Vec<(RouteId, AircraftConfig, Option<u16>)> = commands
        .iter()
        .filter_map(|(_, c)| match c {
            Command::SetFareFactor {
                route,
                config,
                fare_factor_bp,
            } => Some((*route, *config, *fare_factor_bp)),
            _ => None,
        })
        .collect();
    for (_, command) in commands.iter_mut() {
        if let Command::SetRouteFleet { route, assignments } = command {
            for (r, config, factor) in &factors {
                if r == route
                    && let Some(a) = assignments.iter_mut().find(|a| a.config == *config)
                {
                    a.fare_factor_bp = *factor;
                }
            }
        }
    }
}
