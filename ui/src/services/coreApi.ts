import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen, type UnlistenFn } from '@tauri-apps/api/event';
import type { AirlineId } from '../bindings/AirlineId';
import type { AirportDetail } from '../bindings/AirportDetail';
import type { AirportLinks } from '../bindings/AirportLinks';
import type { AirportTrafficMap } from '../bindings/AirportTrafficMap';
import type { FlightSchedule } from '../bindings/FlightSchedule';
import type { EconomyOutlook } from '../bindings/EconomyOutlook';
import type { CompetitorDetail } from '../bindings/CompetitorDetail';
import type { RouteInfo } from '../bindings/RouteInfo';
import type { AircraftCatalog } from '../bindings/AircraftCatalog';
import type { AircraftId } from '../bindings/AircraftId';
import type { AircraftTypeId } from '../bindings/AircraftTypeId';
import type { AirportId } from '../bindings/AirportId';
import type { AirportInfo } from '../bindings/AirportInfo';
import type { BuildInfo } from '../bindings/BuildInfo';
import type { CabinLayout } from '../bindings/CabinLayout';
import type { CabinPreview } from '../bindings/CabinPreview';
import type { ChangeEstimate } from '../bindings/ChangeEstimate';
import type { Command } from '../bindings/Command';
import type { CompanyOverview } from '../bindings/CompanyOverview';
import type { CompetitorRow } from '../bindings/CompetitorRow';
import type { HubOverview } from '../bindings/HubOverview';
import type { ServiceOverview } from '../bindings/ServiceOverview';
import type { PropertyOverview } from '../bindings/PropertyOverview';
import type { VpOverview } from '../bindings/VpOverview';
import type { SlotOverview } from '../bindings/SlotOverview';
import type { ConfigSummary } from '../bindings/ConfigSummary';
import type { DeterminismReport } from '../bindings/DeterminismReport';
import type { FleetRow } from '../bindings/FleetRow';
import type { HistoryPoint } from '../bindings/HistoryPoint';
import type { LoadResult } from '../bindings/LoadResult';
import type { ManualFacts } from '../bindings/ManualFacts';
import type { MarketInfo } from '../bindings/MarketInfo';
import type { MonthlyReport } from '../bindings/MonthlyReport';
import type { PendingState } from '../bindings/PendingState';
import type { Retrofits } from '../bindings/Retrofits';
import type { RouteDetail } from '../bindings/RouteDetail';
import type { RouteId } from '../bindings/RouteId';
import type { RouteNetwork } from '../bindings/RouteNetwork';
import type { RouteRow } from '../bindings/RouteRow';
import type { SaveSummary } from '../bindings/SaveSummary';
import type { ScenarioSummary } from '../bindings/ScenarioSummary';
import type { ScheduleView } from '../bindings/ScheduleView';
import type { ShellInfo } from '../bindings/ShellInfo';
import type { StartChoices } from '../bindings/StartChoices';
import type { TurnProgress } from '../bindings/TurnProgress';
import type { UsedMarketFilter } from '../bindings/UsedMarketFilter';
import type { UsedMarketPage } from '../bindings/UsedMarketPage';
import type { UsedMarketSort } from '../bindings/UsedMarketSort';

/**
 * Typed wrappers around the Tauri commands exposed by `src-tauri`.
 *
 * @remarks
 * This module is the only place that calls `invoke`. Each wrapper's name and
 * arguments match the Rust command in `src-tauri/src/commands.rs`; result
 * types are generated from Rust into `../bindings/`. Every command rejects
 * with an `AppError` object (`{ kind, detail }`).
 */
export const coreApi = {
  /** @returns Whether the page runs inside the Tauri desktop shell. */
  isAvailable(): boolean {
    return isTauri();
  },

  /** @returns The version and platform of the running build. */
  getBuildInfo(): Promise<BuildInfo> {
    return invoke<BuildInfo>('get_build_info');
  },

  /** @returns The scenarios a new game can start from; the first is the default. */
  listScenarios(): Promise<ScenarioSummary[]> {
    return invoke('list_scenarios');
  },

  /**
   * Starts a new game, replacing the one in progress.
   *
   * @param scenario - Scenario key.
   * @param choices - Airline name and home base, if the scenario allows them.
   * @param seed - Master seed; omit to let the core pick one.
   */
  newGame(scenario: string, choices: StartChoices, seed?: number): Promise<CompanyOverview> {
    return invoke('new_game', { scenario, choices, seed: seed ?? null });
  },

  /** @returns The player's route network (or the reference network before a game starts). */
  getRouteNetwork(): Promise<RouteNetwork> {
    return invoke<RouteNetwork>('get_route_network');
  },

  /** @returns The other airlines' open routes for the map (empty before a game starts). */
  getRivalNetwork(): Promise<RouteNetwork> {
    return invoke<RouteNetwork>('get_rival_network');
  },

  /** @returns How busy every airport is and how strong its demand. */
  getAirportTraffic(): Promise<AirportTrafficMap> {
    return invoke('get_airport_traffic');
  },

  /** @returns Supply and demand between an airport and other cities, most demand first. */
  getAirportLinks(airport: AirportId): Promise<AirportLinks> {
    return invoke('get_airport_links', { airport });
  },

  /**
   * @param withRivals - Whether to include the other airlines' flights.
   * @returns Every scheduled flight of the week with its path.
   */
  getFlightSchedule(withRivals: boolean): Promise<FlightSchedule> {
    return invoke('get_flight_schedule', { withRivals });
  },

  /** @returns Every airline in the game, the player's first, with listings of failed ones. */
  getCompetitors(): Promise<CompetitorRow[]> {
    return invoke('get_competitors');
  },

  /** @returns The player's slots at every coordinated airport and the current slot season. */
  getSlotOverview(): Promise<SlotOverview> {
    return invoke('get_slot_overview');
  },

  /** @returns The player's hubs, possible hubs and last month's busiest connecting itineraries. */
  getHubOverview(): Promise<HubOverview> {
    return invoke('get_hub_overview');
  },

  /** @returns The player's VPs, their costs by skill and plan, and last month's actions. */
  getVpOverview(): Promise<VpOverview> {
    return invoke('get_vp_overview');
  },

  /** @returns The player's airport property, building options, stadiums and brand awareness. */
  getPropertyOverview(): Promise<PropertyOverview> {
    return invoke('get_property_overview');
  },

  /**
   * @param airport - The airport.
   * @returns Everything the map's info mode shows about it.
   */
  getAirportDetail(airport: AirportId): Promise<AirportDetail> {
    return invoke('get_airport_detail', { airport });
  },

  /**
   * @param route - Any open route, the player's or another airline's.
   * @returns The map's route popup.
   */
  getRouteInfo(route: RouteId): Promise<RouteInfo> {
    return invoke('get_route_info', { route });
  },

  /**
   * @param airline - The airline to open.
   * @returns Its routes and fleet, if the player may see them.
   */
  getCompetitorDetail(airline: AirlineId): Promise<CompetitorDetail> {
    return invoke('get_competitor_detail', { airline });
  },

  /** @returns The service items on offer and the player's service presets. */
  getServiceOverview(): Promise<ServiceOverview> {
    return invoke('get_service_overview');
  },

  /** @returns Every airport, in ID order. */
  listAirports(): Promise<AirportInfo[]> {
    return invoke('list_airports');
  },

  /** @returns Aircraft types with lease and purchase terms. */
  getAircraftCatalog(): Promise<AircraftCatalog> {
    return invoke('get_aircraft_catalog');
  },

  /**
   * Searches the used aircraft on offer this month.
   *
   * @param filter - What to look for; `null` fields do not restrict.
   * @param sort - Order of the results.
   * @param limit - Most aircraft to return.
   * @returns The first matches and the total.
   */
  getUsedMarket(
    filter: UsedMarketFilter,
    sort: UsedMarketSort,
    limit: number,
  ): Promise<UsedMarketPage> {
    return invoke('get_used_market', { filter, sort, limit });
  },

  /** @returns The rule figures the manual quotes; works without a game in progress. */
  getManualFacts(): Promise<ManualFacts> {
    return invoke('get_manual_facts');
  },

  /**
   * Previews a cabin layout and retrofits.
   *
   * @param aircraftType - The type; ignored when `aircraft` is given.
   * @param cabin - The layout; with `fillEconomy` its economy rows are replaced.
   * @param retrofits - The retrofits.
   * @param fillEconomy - Let the core fill the rest of the cabin with economy rows.
   * @param aircraft - An aircraft of the player, to price changing it.
   */
  getCabinPreview(
    aircraftType: AircraftTypeId,
    cabin: CabinLayout,
    retrofits: Retrofits,
    fillEconomy: boolean,
    aircraft?: AircraftId,
  ): Promise<CabinPreview> {
    return invoke('get_cabin_preview', {
      aircraftType,
      cabin,
      retrofits,
      fillEconomy,
      aircraft: aircraft ?? null,
    });
  },

  /** @returns The configurations of the player's fleet. */
  getFleetConfigs(): Promise<ConfigSummary[]> {
    return invoke('get_fleet_configs');
  },

  /** @returns The company overview, including pending changes. */
  getOverview(): Promise<CompanyOverview> {
    return invoke('get_overview');
  },

  /** @returns The player's open routes. */
  getRoutes(): Promise<RouteRow[]> {
    return invoke('get_routes');
  },

  /** @param route - An open route of the player. */
  getRouteDetail(route: RouteId): Promise<RouteDetail> {
    return invoke('get_route_detail', { route });
  },

  /** @returns The player's fleet. */
  getFleet(): Promise<FleetRow[]> {
    return invoke('get_fleet');
  },

  /** @returns The weekly schedule of every aircraft. */
  getSchedule(): Promise<ScheduleView> {
    return invoke('get_schedule');
  },

  /** @returns The route planner view of a route through these airports, in order. */
  getMarket(stops: AirportId[]): Promise<MarketInfo> {
    return invoke('get_market', { stops });
  },

  /** @returns The pending command queue. */
  getPending(): Promise<PendingState> {
    return invoke('get_pending');
  },

  /**
   * Validates a command and queues it for this turn.
   *
   * @throws An `AppError` of kind `session` if the command breaks a rule.
   */
  submitCommand(command: Command): Promise<PendingState> {
    return invoke('submit_command', { command });
  },

  /** Removes the last queued command. */
  undo(): Promise<PendingState> {
    return invoke('undo');
  },

  /** Queues the last undone command again. */
  redo(): Promise<PendingState> {
    return invoke('redo');
  },

  /** Drops every queued command. */
  clearPending(): Promise<PendingState> {
    return invoke('clear_pending');
  },

  /**
   * Estimates next month's results with and without a command.
   *
   * @param route - Route to report on; omit for the route an `open_route` creates.
   */
  estimate(command: Command, route?: RouteId): Promise<ChangeEstimate> {
    return invoke('estimate', { command, route: route ?? null });
  },

  /** Ends the turn and returns the month's report. */
  endTurn(): Promise<MonthlyReport> {
    return invoke('end_turn');
  },

  /**
   * @param index - Month number from 0; omit for the latest.
   * @returns The report, or `null` if there is none.
   */
  getReport(index?: number): Promise<MonthlyReport | null> {
    return invoke('get_report', { index: index ?? null });
  },

  /** @returns The economy outlook: indices with history and forecast, regions, season curves. */
  getEconomyOutlook(): Promise<EconomyOutlook> {
    return invoke('get_economy_outlook');
  },

  /** @returns Results month by month, oldest first. */
  getHistory(): Promise<HistoryPoint[]> {
    return invoke('get_history');
  },

  /**
   * Saves the game under a name.
   *
   * @returns The file name written.
   */
  saveGame(name: string): Promise<string> {
    return invoke('save_game', { name });
  },

  /** @returns Save files, newest first. */
  listSaves(): Promise<SaveSummary[]> {
    return invoke('list_saves');
  },

  /** Loads a save, replacing the game in progress. */
  loadGame(fileName: string): Promise<LoadResult> {
    return invoke('load_game', { fileName });
  },

  /** Deletes a save file. */
  deleteSave(fileName: string): Promise<void> {
    return invoke('delete_save', { fileName });
  },

  /** @returns How the native window is set up, or `null` if the shell has not finished starting. */
  getShellInfo(): Promise<ShellInfo | null> {
    return invoke('get_shell_info');
  },

  /**
   * Subscribes to turn progress while a turn is being settled.
   *
   * @returns A function that ends the subscription.
   */
  onTurnProgress(handler: (progress: TurnProgress) => void): Promise<UnlistenFn> {
    return listen<TurnProgress>('turn-progress', (event) => handler(event.payload));
  },

  /**
   * Runs the reference scenario and returns its final state hash.
   *
   * @param turns - Number of monthly turns to simulate (1-1200).
   * @throws An `AppError` if `turns` is out of range.
   */
  runDeterminismCheck(turns: number): Promise<DeterminismReport> {
    return invoke<DeterminismReport>('run_determinism_check', { turns });
  },
};
