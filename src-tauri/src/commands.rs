//! Commands and queries exposed to the UI.
//!
//! Every function here is a thin adapter: it locks the game, hands the work
//! to `sim-core` (on a blocking worker thread when it may take a while) and
//! returns serialisable results. The returned types are mirrored to
//! TypeScript in `ui/src/bindings/`. No game rule lives here.

use std::path::PathBuf;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

use serde::Serialize;
use sim_ai::{MAX_AI_AIRLINES, found_rivals};
use sim_core::cabin::{CabinLayout, Retrofits};
use sim_core::command::Command;
use sim_core::connections::{HubOverview, hub_overview};
use sim_core::estimate::ChangeEstimate;
use sim_core::ids::{AircraftId, AircraftTypeId, AirlineId, AirportId, RouteId};
use sim_core::intel::{self, AirportDetail, CompetitorDetail, RouteInfo};
use sim_core::manual::{ManualFacts, manual_facts};
use sim_core::outlook::{EconomyOutlook, economy_outlook};
use sim_core::property::{PropertyOverview, property_overview};
use sim_core::query::{
    self, AircraftCatalog, AirportInfo, CabinPreview, CompanyOverview, CompetitorRow, ConfigSummary, FleetRow,
    HistoryPoint, MarketInfo, MonthlyReport, RouteDetail, RouteRow, ScheduleView,
};
use sim_core::scenario::{PLAYER, StartChoices};
use sim_core::service::{ServiceOverview, service_overview};
use sim_core::session::{PendingCommand, Session};
use sim_core::slots::{SlotOverview, slot_overview};
use sim_core::traffic::{self, AirportLinks, AirportTrafficMap, FlightSchedule};
use sim_core::turn::{AiTurn, TurnStage, advance_month_with_ai};
use sim_core::used_market::{UsedMarketFilter, UsedMarketPage, UsedMarketSort, used_market};
use sim_core::view::{RouteNetwork, rival_network, route_network};
use sim_core::vp::{VpOverview, vp_overview};
use tauri::{AppHandle, Emitter, Manager, State};
use ts_rs::TS;

use crate::error::AppError;
use crate::saves::{self, SaveSummary};
use crate::state::{AppState, BaseData, Game, REFERENCE_SCENARIO, ScenarioSummary, lock};

/// Name of the event that reports turn progress; its payload is [`TurnProgress`].
pub const TURN_PROGRESS_EVENT: &str = "turn-progress";

/// Version and platform of the running build, shown in the UI.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct BuildInfo {
    /// Version shown to the player: the release version from `Cargo.toml`, or
    /// `git-<short commit hash>` for a development build from `main`.
    pub version: String,
    /// Operating system the binary was built for, e.g. `windows`, `macos`, `linux`.
    pub target_os: String,
    /// CPU architecture the binary was built for, e.g. `x86_64`, `aarch64`.
    pub target_arch: String,
}

/// Result of [`run_determinism_check`].
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct DeterminismReport {
    /// Number of turns simulated.
    pub turns: u32,
    /// In-game year of the last simulated month.
    pub final_year: u32,
    /// In-game month (1-12) of the last simulated month.
    pub final_month: u8,
    /// State hash after the last turn, 64 hexadecimal digits.
    pub final_hash: String,
    /// Wall-clock time the run took, in milliseconds.
    pub elapsed_ms: u32,
}

/// The pending command queue as the UI shows it.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct PendingState {
    /// Queued commands in the order they will be applied.
    pub commands: Vec<PendingCommand>,
    /// Whether there is a command to undo.
    pub can_undo: bool,
    /// Whether there is a command to redo.
    pub can_redo: bool,
}

/// Payload of the [`TURN_PROGRESS_EVENT`] event.
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct TurnProgress {
    /// The stage about to run.
    pub stage: TurnStage,
    /// Its position, 1-based.
    pub number: u8,
    /// Number of stages.
    pub count: u8,
}

/// Result of [`load_game`].
#[derive(Debug, Clone, Serialize, TS)]
#[ts(export)]
#[serde(rename_all = "camelCase")]
pub struct LoadResult {
    /// The loaded company.
    pub overview: CompanyOverview,
    /// Queued commands in the save that no longer applied and were dropped.
    pub dropped_commands: u32,
}

fn pending_state(session: &Session) -> PendingState {
    PendingState {
        commands: session.pending().to_vec(),
        can_undo: !session.pending().is_empty(),
        can_redo: session.can_redo(),
    }
}

/// Runs `f` on the game in progress.
fn with_game<T>(state: &AppState, f: impl FnOnce(&BaseData, &mut Game) -> Result<T, AppError>) -> Result<T, AppError> {
    let data = state.base_data()?;
    let mut slot = state.lock_game();
    let game = slot.as_mut().ok_or(AppError::NoGame)?;
    f(&data, game)
}

fn overview(data: &BaseData, session: &Session) -> Result<CompanyOverview, AppError> {
    query::company_overview(
        session.preview(),
        &data.game,
        session.player(),
        session.pending_charges_cents(),
    )
    .ok_or(AppError::NoGame)
}

fn saves_dir(app: &AppHandle) -> Result<PathBuf, AppError> {
    Ok(app.path().app_data_dir()?.join("saves"))
}

/// Returns the version and platform of the running build.
#[tauri::command]
pub fn get_build_info() -> BuildInfo {
    BuildInfo {
        version: env!("APP_DISPLAY_VERSION").to_string(),
        target_os: std::env::consts::OS.to_string(),
        target_arch: std::env::consts::ARCH.to_string(),
    }
}

/// Lists the scenarios a new game can start from; the first is the default.
///
/// # Errors
/// [`AppError::Data`] if the embedded data is invalid.
#[tauri::command]
pub fn list_scenarios(state: State<'_, AppState>) -> Result<Vec<ScenarioSummary>, AppError> {
    let data = state.base_data()?;
    data.scenarios
        .iter()
        .map(|(key, s)| {
            Ok(ScenarioSummary {
                key: key.clone(),
                name: s.name.clone(),
                description: s.description.clone(),
                custom_start: s.custom_start,
                default_home_base: data
                    .game
                    .airport_id(&s.airline.home_base)
                    .ok_or_else(|| AppError::Data(format!("unknown home base {}", s.airline.home_base)))?,
                default_airline_name: s.airline.name.clone(),
                default_ai_airlines: s.ai_airlines,
                max_ai_airlines: MAX_AI_AIRLINES,
            })
        })
        .collect()
}

/// Starts a new game, replacing the one in progress (which is not saved).
///
/// # Arguments
/// * `scenario` - Key from [`list_scenarios`].
/// * `choices` - Airline name and home base, if the scenario allows them.
/// * `seed` - Master seed; `None` picks one from the clock.
///
/// # Errors
/// [`AppError::UnknownScenario`] or [`AppError::Scenario`] if the game cannot start.
#[tauri::command]
pub fn new_game(
    scenario: String,
    choices: StartChoices,
    seed: Option<u32>,
    state: State<'_, AppState>,
) -> Result<CompanyOverview, AppError> {
    let data = state.base_data()?;
    let s = data
        .scenario(&scenario)
        .ok_or_else(|| AppError::UnknownScenario(scenario.clone()))?;
    // The clock only picks the seed; the simulation itself never reads it.
    let seed = seed.map_or_else(
        || {
            SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| u64::from(d.subsec_nanos()) ^ d.as_secs())
        },
        u64::from,
    );
    let mut world = s
        .build_world_with(&data.game, seed, &choices)
        .map_err(|e| AppError::Scenario(e.to_string()))?;
    let rivals = choices.ai_airlines.unwrap_or(s.ai_airlines).min(MAX_AI_AIRLINES);
    found_rivals(&mut world, &data.game, data.ai.config(), rivals);
    let session = Session::new(world, PLAYER, Vec::new());
    let result = overview(&data, &session)?;
    *state.lock_game() = Some(Game { scenario, session });
    Ok(result)
}

/// Returns the player's route network for the map: the game in progress
/// (with pending changes), or the reference scenario's network when no game
/// has started.
///
/// # Errors
/// [`AppError::Data`] if the base data is invalid.
#[tauri::command]
pub fn get_route_network(state: State<'_, AppState>) -> Result<RouteNetwork, AppError> {
    let data = state.base_data()?;
    if let Some(game) = state.lock_game().as_ref() {
        return Ok(route_network(game.session.preview(), &data.game, game.session.player()));
    }
    Ok((*state.reference_network()?).clone())
}

/// Returns the other airlines' route networks for the map's competitor
/// layer; empty when no game has started.
///
/// # Errors
/// [`AppError::Data`] if the base data is invalid.
#[tauri::command]
pub fn get_rival_network(state: State<'_, AppState>) -> Result<RouteNetwork, AppError> {
    let data = state.base_data()?;
    Ok(match state.lock_game().as_ref() {
        Some(game) => rival_network(game.session.preview(), &data.game, game.session.player()),
        None => RouteNetwork {
            airports: Vec::new(),
            routes: Vec::new(),
        },
    })
}

/// Lists the airlines in the game: the player's first, then by last
/// month's revenue, with bankrupt AI airlines for sale.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_competitors(state: State<'_, AppState>) -> Result<Vec<CompetitorRow>, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        Ok(query::competitors(
            s.preview(),
            &data.game,
            s.player(),
            s.reports().last(),
        ))
    })
}

/// Returns the player's slots at every coordinated airport and the current
/// slot season, with queued route changes counted in what the schedule needs.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_slot_overview(state: State<'_, AppState>) -> Result<SlotOverview, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        Ok(slot_overview(s.preview(), &data.game, s.player()))
    })
}

/// Returns the player's hubs, airports that could become hubs and last
/// month's busiest connecting itineraries.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_hub_overview(state: State<'_, AppState>) -> Result<HubOverview, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        Ok(hub_overview(s.preview(), &data.game, s.player(), s.reports().last()))
    })
}

/// Returns the service items on offer and the player's service presets.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the player's airline is missing.
#[tauri::command]
pub fn get_service_overview(state: State<'_, AppState>) -> Result<ServiceOverview, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        service_overview(s.preview(), &data.game.rules.service, s.player()).ok_or(AppError::NotFound)
    })
}

/// Returns the player's VPs, what each would cost by skill and plan, and
/// what they did last month.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the player's airline is missing.
#[tauri::command]
pub fn get_vp_overview(state: State<'_, AppState>) -> Result<VpOverview, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        vp_overview(s.preview(), &data.game.rules.vp, s.player(), s.reports().last()).ok_or(AppError::NotFound)
    })
}

/// Returns the player's airport property, what it could build where it
/// flies, the stadiums for sale in the cities it serves and its brand awareness.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the player's airline is missing.
#[tauri::command]
pub fn get_property_overview(state: State<'_, AppState>) -> Result<PropertyOverview, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        property_overview(s.preview(), &data.game, s.player(), s.reports().last()).ok_or(AppError::NotFound)
    })
}

/// Returns everything the map's info mode shows about an airport.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the airport does not exist.
#[tauri::command]
pub fn get_airport_detail(airport: AirportId, state: State<'_, AppState>) -> Result<AirportDetail, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        intel::airport_detail(s.preview(), &data.game, s.player(), airport, s.reports().last())
            .ok_or(AppError::NotFound)
    })
}

/// Returns how busy every airport is and how strong its demand, for the map.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_airport_traffic(state: State<'_, AppState>) -> Result<AirportTrafficMap, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        Ok(traffic::airport_traffic(s.preview(), &data.game, s.player()))
    })
}

/// Returns supply and demand between an airport and other cities, for the map.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the airport does not exist.
#[tauri::command]
pub fn get_airport_links(airport: AirportId, state: State<'_, AppState>) -> Result<AirportLinks, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        traffic::airport_links(s.preview(), &data.game, s.player(), airport).ok_or(AppError::NotFound)
    })
}

/// Returns every scheduled flight of the week, for the map's live flights.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_flight_schedule(with_rivals: bool, state: State<'_, AppState>) -> Result<FlightSchedule, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        Ok(traffic::flight_schedule(
            s.preview(),
            &data.game,
            s.player(),
            with_rivals,
        ))
    })
}

/// Returns the map popup of any open route, the player's or a rival's.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the route does not exist or is closed.
#[tauri::command]
pub fn get_route_info(route: RouteId, state: State<'_, AppState>) -> Result<RouteInfo, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        intel::route_info(s.preview(), &data.game, s.player(), route, s.reports().last()).ok_or(AppError::NotFound)
    })
}

/// Returns one airline's routes and fleet for the Competitors screen.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress; [`AppError::NotFound`]
/// if the airline does not exist.
#[tauri::command]
pub fn get_competitor_detail(airline: AirlineId, state: State<'_, AppState>) -> Result<CompetitorDetail, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        intel::competitor_detail(s.preview(), &data.game, s.player(), airline, s.reports().last())
            .ok_or(AppError::NotFound)
    })
}

/// Lists every airport for the map and the home base picker.
///
/// # Errors
/// [`AppError::Data`] if the base data is invalid.
#[tauri::command]
pub fn list_airports(state: State<'_, AppState>) -> Result<Vec<AirportInfo>, AppError> {
    Ok(query::airports(&state.base_data()?.game))
}

/// Returns the rule figures the in-game manual quotes. Needs no game in progress.
///
/// # Errors
/// [`AppError::Data`] if the base data is invalid.
#[tauri::command]
pub fn get_manual_facts(state: State<'_, AppState>) -> Result<ManualFacts, AppError> {
    Ok(manual_facts(&state.base_data()?.game.rules))
}

/// Lists the aircraft types and the lease and purchase terms. Suggested
/// cabin presets follow the player's service defaults when a game is in
/// progress.
///
/// # Errors
/// [`AppError::Data`] if the base data is invalid.
#[tauri::command]
pub fn get_aircraft_catalog(state: State<'_, AppState>) -> Result<AircraftCatalog, AppError> {
    let data = state.base_data()?;
    let (defaults, turn) = state
        .lock_game()
        .as_ref()
        .map(|game| {
            let s = &game.session;
            let defaults = s.preview().airline(s.player()).map(|a| a.service_defaults);
            (defaults.unwrap_or_default(), s.preview().date.turn_index())
        })
        .unwrap_or_default();
    Ok(query::aircraft_catalog(&data.game, &defaults, turn))
}

/// Searches the used aircraft on offer this month. Aircraft the pending
/// commands buy or lease are already gone.
///
/// # Arguments
/// * `limit` - Most aircraft to return; the result also has the total.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_used_market(
    filter: UsedMarketFilter,
    sort: UsedMarketSort,
    limit: u32,
    state: State<'_, AppState>,
) -> Result<UsedMarketPage, AppError> {
    with_game(&state, |data, game| {
        let world = game.session.preview();
        Ok(used_market(world, &data.game, &filter, sort, limit as usize))
    })
}

/// Previews a cabin layout and retrofits on a type, or on one of the
/// player's aircraft (then also pricing the change). With `fill_economy`
/// the economy rows are refilled to use the rest of the cabin.
///
/// # Errors
/// [`AppError::NotFound`] for an unknown type or aircraft.
#[tauri::command]
pub fn get_cabin_preview(
    aircraft_type: AircraftTypeId,
    cabin: CabinLayout,
    retrofits: Retrofits,
    fill_economy: bool,
    aircraft: Option<AircraftId>,
    state: State<'_, AppState>,
) -> Result<CabinPreview, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        if let Some(id) = aircraft
            && s.preview()
                .aircraft
                .get(id.index())
                .is_none_or(|a| a.airline != s.player())
        {
            return Err(AppError::NotFound);
        }
        query::cabin_preview(
            s.preview(),
            &data.game,
            aircraft_type,
            &cabin,
            retrofits,
            fill_economy,
            aircraft,
        )
        .ok_or(AppError::NotFound)
    })
}

/// Lists the configurations of the player's fleet with their aircraft counts.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_fleet_configs(state: State<'_, AppState>) -> Result<Vec<ConfigSummary>, AppError> {
    with_game(&state, |data, game| {
        Ok(query::fleet_configs(
            game.session.preview(),
            &data.game,
            game.session.player(),
        ))
    })
}

/// Returns the player's company overview (with pending changes).
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_overview(state: State<'_, AppState>) -> Result<CompanyOverview, AppError> {
    with_game(&state, |data, game| overview(data, &game.session))
}

/// Lists the player's open routes with last month's results.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_routes(state: State<'_, AppState>) -> Result<Vec<RouteRow>, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        Ok(query::route_list(
            s.preview(),
            &data.game,
            s.player(),
            s.reports().last(),
        ))
    })
}

/// Returns the detail of one of the player's open routes.
///
/// # Errors
/// [`AppError::NotFound`] if the route is not an open route of the player.
#[tauri::command]
pub fn get_route_detail(route: RouteId, state: State<'_, AppState>) -> Result<RouteDetail, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        query::route_detail(s.preview(), &data.game, s.player(), route, s.reports()).ok_or(AppError::NotFound)
    })
}

/// Lists the player's fleet.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_fleet(state: State<'_, AppState>) -> Result<Vec<FleetRow>, AppError> {
    with_game(&state, |data, game| {
        Ok(query::fleet(game.session.preview(), &data.game, game.session.player()))
    })
}

/// Returns the weekly schedule of the player's aircraft.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_schedule(state: State<'_, AppState>) -> Result<ScheduleView, AppError> {
    with_game(&state, |data, game| {
        Ok(query::schedule(
            game.session.preview(),
            &data.game,
            game.session.player(),
        ))
    })
}

/// Describes a route through a list of airports for the route planner.
///
/// # Errors
/// [`AppError::NotFound`] if an airport does not exist or fewer than two are given.
#[tauri::command]
pub fn get_market(stops: Vec<AirportId>, state: State<'_, AppState>) -> Result<MarketInfo, AppError> {
    with_game(&state, |data, game| {
        query::market_info(game.session.preview(), &data.game, game.session.player(), &stops).ok_or(AppError::NotFound)
    })
}

/// Returns the pending command queue.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_pending(state: State<'_, AppState>) -> Result<PendingState, AppError> {
    with_game(&state, |_, game| Ok(pending_state(&game.session)))
}

/// Validates a command and adds it to the pending queue.
///
/// # Errors
/// [`AppError::Session`] if the command breaks a rule; nothing is queued then.
#[tauri::command]
pub fn submit_command(command: Command, state: State<'_, AppState>) -> Result<PendingState, AppError> {
    with_game(&state, |data, game| {
        game.session.submit(&data.game, command)?;
        Ok(pending_state(&game.session))
    })
}

/// Removes the last pending command.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn undo(state: State<'_, AppState>) -> Result<PendingState, AppError> {
    with_game(&state, |data, game| {
        game.session.undo(&data.game);
        Ok(pending_state(&game.session))
    })
}

/// Queues again the last undone command.
///
/// # Errors
/// [`AppError::Session`] if it no longer applies.
#[tauri::command]
pub fn redo(state: State<'_, AppState>) -> Result<PendingState, AppError> {
    with_game(&state, |data, game| {
        game.session.redo(&data.game)?;
        Ok(pending_state(&game.session))
    })
}

/// Drops every pending command.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn clear_pending(state: State<'_, AppState>) -> Result<PendingState, AppError> {
    with_game(&state, |_, game| {
        game.session.clear_pending();
        Ok(pending_state(&game.session))
    })
}

/// Estimates what queuing `command` would do to next month's results.
///
/// # Arguments
/// * `route` - Route to report on; `None` for the route an `open_route` creates.
///
/// # Errors
/// [`AppError::Session`] if the command would be rejected.
#[tauri::command]
pub async fn estimate(
    command: Command,
    route: Option<RouteId>,
    state: State<'_, AppState>,
) -> Result<ChangeEstimate, AppError> {
    let data = state.base_data()?;
    let game = state.game.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let slot = lock(&game);
        let game = slot.as_ref().ok_or(AppError::NoGame)?;
        Ok(game.session.estimate(&data.game, &command, route)?)
    })
    .await
    .map_err(|e| AppError::Data(e.to_string()))?
}

/// Ends the turn: simulates the month on a worker thread, emitting
/// [`TURN_PROGRESS_EVENT`] before each stage, then writes an autosave.
///
/// # Returns
/// The month's report.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress. A failed autosave does not
/// fail the turn; it is logged.
#[tauri::command]
pub async fn end_turn(app: AppHandle, state: State<'_, AppState>) -> Result<MonthlyReport, AppError> {
    let data = state.base_data()?;
    let game = state.game.clone();
    let dir = saves_dir(&app);
    tauri::async_runtime::spawn_blocking(move || {
        let mut slot = lock(&game);
        let game = slot.as_mut().ok_or(AppError::NoGame)?;
        let report = game
            .session
            .end_turn(&data.game, &data.ai, &mut |stage| {
                let _ = app.emit(
                    TURN_PROGRESS_EVENT,
                    TurnProgress {
                        stage,
                        number: stage.number(),
                        count: TurnStage::COUNT,
                    },
                );
            })
            .clone();
        let session = &game.session;
        let monthly =
            query::monthly_report(session.world(), &data.game, session.player(), &report).ok_or(AppError::NoGame)?;
        let autosave = dir.and_then(|dir| {
            saves::write(
                &dir,
                &saves::autosave_file_name(report.date.turn_index()),
                &saves::snapshot(&data.game, game),
            )
        });
        if let Err(error) = autosave {
            tracing::warn!(?error, "autosave failed");
        }
        Ok(monthly)
    })
    .await
    .map_err(|e| AppError::Data(e.to_string()))?
}

/// Returns a monthly report.
///
/// # Arguments
/// * `index` - Month number counting the first played month as 0; `None`
///   for the latest.
///
/// # Returns
/// `None` if no month has been played yet or the index is past the last one.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_report(index: Option<u32>, state: State<'_, AppState>) -> Result<Option<MonthlyReport>, AppError> {
    with_game(&state, |data, game| {
        let s = &game.session;
        let report = match index {
            Some(i) => s.reports().get(i as usize),
            None => s.reports().last(),
        };
        Ok(report.and_then(|r| query::monthly_report(s.world(), &data.game, s.player(), r)))
    })
}

/// Returns the player's results month by month for the charts.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_history(state: State<'_, AppState>) -> Result<Vec<HistoryPoint>, AppError> {
    with_game(&state, |_, game| {
        Ok(query::history(game.session.reports(), game.session.player()))
    })
}

/// Returns the economy outlook: business-cycle and fuel indices with history
/// and forecast, the economic regions and the season curves.
///
/// # Errors
/// [`AppError::NoGame`] if no game is in progress.
#[tauri::command]
pub fn get_economy_outlook(state: State<'_, AppState>) -> Result<EconomyOutlook, AppError> {
    with_game(&state, |data, game| {
        Ok(economy_outlook(
            game.session.world(),
            &data.game,
            game.session.reports(),
            game.session.player(),
        ))
    })
}

/// Saves the game in progress under a player-chosen name, replacing a save
/// with the same name.
///
/// # Returns
/// The file name written.
///
/// # Errors
/// [`AppError::InvalidSaveName`] or [`AppError::Save`].
#[tauri::command]
pub fn save_game(name: String, app: AppHandle, state: State<'_, AppState>) -> Result<String, AppError> {
    let file_name = saves::file_name_for(&name)?;
    let dir = saves_dir(&app)?;
    with_game(&state, |data, game| {
        saves::write(&dir, &file_name, &saves::snapshot(&data.game, game))
    })?;
    Ok(file_name)
}

/// Lists the save files, newest first.
///
/// # Errors
/// [`AppError::Save`] if the save folder cannot be located.
#[tauri::command]
pub fn list_saves(app: AppHandle) -> Result<Vec<SaveSummary>, AppError> {
    Ok(saves::list(&saves_dir(&app)?))
}

/// Loads a save, replacing the game in progress.
///
/// # Errors
/// [`AppError::NotFound`] for a bad file name, [`AppError::Save`] if the file
/// cannot be read, [`AppError::UnknownScenario`] if its scenario is not in
/// this build.
#[tauri::command]
pub async fn load_game(file_name: String, app: AppHandle, state: State<'_, AppState>) -> Result<LoadResult, AppError> {
    let data = state.base_data()?;
    let path = saves::path_in(&saves_dir(&app)?, &file_name)?;
    let save = tauri::async_runtime::spawn_blocking(move || sim_save::read_save(&path))
        .await
        .map_err(|e| AppError::Data(e.to_string()))??;
    if data.scenario(&save.meta.scenario).is_none() {
        return Err(AppError::UnknownScenario(save.meta.scenario));
    }
    let (session, dropped) = Session::restore(
        save.world,
        PLAYER,
        save.reports,
        &save.pending,
        &save.city_codes,
        &data.game,
    );
    let result = LoadResult {
        overview: overview(&data, &session)?,
        dropped_commands: u32::try_from(dropped).unwrap_or(u32::MAX),
    };
    *state.lock_game() = Some(Game {
        scenario: save.meta.scenario,
        session,
    });
    Ok(result)
}

/// Deletes a save file.
///
/// # Errors
/// [`AppError::NotFound`] for a bad file name, [`AppError::Save`] if the file
/// cannot be removed.
#[tauri::command]
pub fn delete_save(file_name: String, app: AppHandle) -> Result<(), AppError> {
    let path = saves::path_in(&saves_dir(&app)?, &file_name)?;
    std::fs::remove_file(path).map_err(|e| AppError::Save(e.to_string()))
}

/// Runs the reference scenario (with its scripted commands) for `turns`
/// months and returns the final state hash, so players and testers can
/// compare it across machines.
///
/// # Errors
/// [`AppError::InvalidArgument`] if `turns` is 0 or above 1200,
/// [`AppError::Data`] if the base data is invalid.
#[tauri::command]
pub async fn run_determinism_check(turns: u32, state: State<'_, AppState>) -> Result<DeterminismReport, AppError> {
    if !(1..=1200).contains(&turns) {
        return Err(AppError::InvalidArgument("turns must be between 1 and 1200".into()));
    }
    let data = state.base_data()?;
    tauri::async_runtime::spawn_blocking(move || {
        let started = Instant::now();
        let scenario = data
            .scenario(REFERENCE_SCENARIO)
            .ok_or_else(|| AppError::UnknownScenario(REFERENCE_SCENARIO.into()))?;
        let mut world = scenario
            .build_world(&data.game, scenario.seed)
            .map_err(|e| AppError::Scenario(e.to_string()))?;
        found_rivals(&mut world, &data.game, data.ai.config(), scenario.ai_airlines);
        let mut last_date = world.date;
        let mut last_report = None;
        for _ in 0..turns {
            let commands = scenario
                .commands_for_turn(&world, &data.game)
                .map_err(|e| AppError::Scenario(e.to_string()))?;
            let turn = AiTurn {
                ai: &data.ai,
                last_report: last_report.as_ref(),
            };
            let report = advance_month_with_ai(&mut world, &data.game, &commands, turn, &mut |_| {});
            last_date = report.date;
            last_report = Some(report);
        }
        let elapsed_ms = u32::try_from(started.elapsed().as_millis()).unwrap_or(u32::MAX);
        Ok(DeterminismReport {
            turns,
            final_year: last_date.year,
            final_month: last_date.month,
            final_hash: world.state_hash().to_hex(),
            elapsed_ms,
        })
    })
    .await
    .map_err(|e| AppError::Data(e.to_string()))?
}
