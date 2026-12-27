import {
  keepPreviousData,
  type QueryClient,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import type { AirlineId } from '../bindings/AirlineId';
import type { AircraftId } from '../bindings/AircraftId';
import type { AircraftTypeId } from '../bindings/AircraftTypeId';
import type { AirportId } from '../bindings/AirportId';
import type { CabinLayout } from '../bindings/CabinLayout';
import type { Command } from '../bindings/Command';
import type { Retrofits } from '../bindings/Retrofits';
import type { RouteId } from '../bindings/RouteId';
import type { StartChoices } from '../bindings/StartChoices';
import type { UsedMarketFilter } from '../bindings/UsedMarketFilter';
import type { UsedMarketSort } from '../bindings/UsedMarketSort';
import i18n from '../i18n';
import { coreApi } from '../services/coreApi';
import { useUiStore } from '../stores/uiStore';

/**
 * React Query hooks for the core's queries and commands.
 *
 * @remarks
 * Every query whose result depends on the game in progress lives under the
 * `game` key, so one invalidation refreshes all screens after a command, a
 * turn or a load. Static data (airports, catalog, scenarios) is cached for
 * the whole session.
 */
export const GAME_KEY = 'game';

/** Refetches every query that depends on the game in progress. */
export function invalidateGame(client: QueryClient): Promise<void> {
  return client.invalidateQueries({ queryKey: [GAME_KEY] });
}

/** The company overview (header, finance screen). */
export function useOverview() {
  return useQuery({ queryKey: [GAME_KEY, 'overview'], queryFn: coreApi.getOverview });
}

/** The player's route network for the map. */
export function useRouteNetwork() {
  return useQuery({ queryKey: [GAME_KEY, 'network'], queryFn: coreApi.getRouteNetwork });
}

/**
 * The other airlines' routes for the map's competitor layer.
 *
 * @param isEnabled - Whether the layer is shown; the query waits until it is.
 */
export function useRivalNetwork(isEnabled: boolean) {
  return useQuery({
    queryKey: [GAME_KEY, 'rivalNetwork'],
    queryFn: coreApi.getRivalNetwork,
    enabled: isEnabled,
  });
}

/** Every airport's flights and demand for the map's airport view; idle unless `isEnabled`. */
export function useAirportTraffic(isEnabled: boolean) {
  return useQuery({
    queryKey: [GAME_KEY, 'airportTraffic'],
    queryFn: coreApi.getAirportTraffic,
    enabled: isEnabled,
  });
}

/** Supply and demand between one airport and other cities; idle while `airport` is `null`. */
export function useAirportLinks(airport: AirportId | null) {
  return useQuery({
    queryKey: [GAME_KEY, 'airportLinks', airport],
    queryFn: () => coreApi.getAirportLinks(airport as AirportId),
    enabled: airport !== null,
  });
}

/**
 * The week's flights for the map's live flights.
 *
 * @param isEnabled - Whether live flights are shown; the query waits until they are.
 * @param withRivals - Whether to include the other airlines' flights.
 */
export function useFlightSchedule(isEnabled: boolean, withRivals: boolean) {
  return useQuery({
    queryKey: [GAME_KEY, 'flightSchedule', withRivals],
    queryFn: () => coreApi.getFlightSchedule(withRivals),
    enabled: isEnabled,
    placeholderData: keepPreviousData,
  });
}

/** Every airline in the game (competitor screen, names in reports). */
export function useCompetitors() {
  return useQuery({ queryKey: [GAME_KEY, 'competitors'], queryFn: coreApi.getCompetitors });
}

/** The player's slots at coordinated airports (slot screen). */
export function useSlotOverview() {
  return useQuery({ queryKey: [GAME_KEY, 'slots'], queryFn: coreApi.getSlotOverview });
}

/** The player's hubs and connecting itineraries (hub screen). */
export function useHubOverview() {
  return useQuery({ queryKey: [GAME_KEY, 'hubs'], queryFn: coreApi.getHubOverview });
}

/** The player's VPs (VP screen). */
export function useVpOverview() {
  return useQuery({ queryKey: [GAME_KEY, 'vps'], queryFn: coreApi.getVpOverview });
}

/** The player's airport property, stadiums and awareness (property screen). */
export function usePropertyOverview() {
  return useQuery({ queryKey: [GAME_KEY, 'property'], queryFn: coreApi.getPropertyOverview });
}

/** Everything the map's info mode shows about one airport; idle while `airport` is `null`. */
export function useAirportDetail(airport: AirportId | null) {
  return useQuery({
    queryKey: [GAME_KEY, 'airport', airport],
    queryFn: () => coreApi.getAirportDetail(airport as AirportId),
    enabled: airport !== null,
  });
}

/** The map's popup of one route, any airline's; idle while `route` is `null`. */
export function useRouteInfo(route: RouteId | null) {
  return useQuery({
    queryKey: [GAME_KEY, 'route-info', route],
    queryFn: () => coreApi.getRouteInfo(route as RouteId),
    enabled: route !== null,
  });
}

/** One airline's routes and fleet (Competitors screen); idle while `airline` is `null`. */
export function useCompetitorDetail(airline: AirlineId | null) {
  return useQuery({
    queryKey: [GAME_KEY, 'competitor', airline],
    queryFn: () => coreApi.getCompetitorDetail(airline as AirlineId),
    enabled: airline !== null,
  });
}

/** The service items and the player's service presets. */
export function useServiceOverview() {
  return useQuery({ queryKey: [GAME_KEY, 'service'], queryFn: coreApi.getServiceOverview });
}

/** The route list. */
export function useRoutes() {
  return useQuery({ queryKey: [GAME_KEY, 'routes'], queryFn: coreApi.getRoutes });
}

/** One route's detail; disabled while no route is selected. */
export function useRouteDetail(route: RouteId | null) {
  return useQuery({
    queryKey: [GAME_KEY, 'route', route],
    queryFn: () => coreApi.getRouteDetail(route as RouteId),
    enabled: route !== null,
  });
}

/** The fleet. */
export function useFleet() {
  return useQuery({ queryKey: [GAME_KEY, 'fleet'], queryFn: coreApi.getFleet });
}

/** The configurations of the fleet with their aircraft counts. */
export function useFleetConfigs() {
  return useQuery({ queryKey: [GAME_KEY, 'fleetConfigs'], queryFn: coreApi.getFleetConfigs });
}

/**
 * The core's preview of a cabin layout and retrofits.
 *
 * @param aircraftType - The type.
 * @param cabin - The layout; `null` disables the query.
 * @param retrofits - The retrofits.
 * @param aircraft - An aircraft to price a change for.
 * @remarks
 * The economy rows are always refilled by the core, so the editor only sets
 * the premium cabins and the legroom. Keeps the previous preview while a new
 * one loads.
 */
export function useCabinPreview(
  aircraftType: AircraftTypeId,
  cabin: CabinLayout | null,
  retrofits: Retrofits,
  aircraft?: AircraftId,
) {
  return useQuery({
    queryKey: [GAME_KEY, 'cabinPreview', aircraftType, cabin, retrofits, aircraft ?? null],
    queryFn: () =>
      coreApi.getCabinPreview(aircraftType, cabin as CabinLayout, retrofits, true, aircraft),
    enabled: cabin !== null,
    placeholderData: keepPreviousData,
  });
}

/** The weekly schedule. */
export function useSchedule() {
  return useQuery({ queryKey: [GAME_KEY, 'schedule'], queryFn: coreApi.getSchedule });
}

/** The route planner view of a route through `stops`; disabled for fewer than two. */
export function useMarket(stops: AirportId[]) {
  return useQuery({
    queryKey: [GAME_KEY, 'market', stops],
    queryFn: () => coreApi.getMarket(stops),
    enabled: stops.length >= 2,
    placeholderData: keepPreviousData,
  });
}

/** The pending command queue. */
export function usePending() {
  return useQuery({ queryKey: [GAME_KEY, 'pending'], queryFn: coreApi.getPending });
}

/** A monthly report; `undefined` index means the latest. */
export function useReport(index?: number) {
  return useQuery({
    queryKey: [GAME_KEY, 'report', index ?? 'latest'],
    queryFn: () => coreApi.getReport(index),
  });
}

/** Month-by-month history for charts. */
export function useHistory() {
  return useQuery({ queryKey: [GAME_KEY, 'history'], queryFn: coreApi.getHistory });
}

/** The economy outlook (economy screen). */
export function useEconomyOutlook() {
  return useQuery({ queryKey: [GAME_KEY, 'economy'], queryFn: coreApi.getEconomyOutlook });
}

/** Every airport (static). */
export function useAirports() {
  return useQuery({ queryKey: ['airports'], queryFn: coreApi.listAirports, staleTime: Infinity });
}

/**
 * Aircraft types and contract terms. Part of the game queries because the
 * suggested cabin presets follow the airline's service defaults.
 */
export function useCatalog() {
  return useQuery({ queryKey: [GAME_KEY, 'catalog'], queryFn: coreApi.getAircraftCatalog });
}

/**
 * Used aircraft on offer that match a filter.
 *
 * @param filter - What to look for; pass a debounced one.
 * @param sort - Order of the results.
 * @param limit - Most aircraft to return.
 * @remarks Keeps the previous results while new ones load.
 */
export function useUsedMarket(filter: UsedMarketFilter, sort: UsedMarketSort, limit: number) {
  return useQuery({
    queryKey: [GAME_KEY, 'usedMarket', filter, sort, limit],
    queryFn: () => coreApi.getUsedMarket(filter, sort, limit),
    placeholderData: keepPreviousData,
  });
}

/** Rule figures the manual quotes (static). */
export function useManualFacts() {
  return useQuery({ queryKey: ['manual-facts'], queryFn: coreApi.getManualFacts });
}

/** Scenarios for a new game (static). */
export function useScenarios() {
  return useQuery({ queryKey: ['scenarios'], queryFn: coreApi.listScenarios, staleTime: Infinity });
}

/** Save files on disk. */
export function useSaves() {
  return useQuery({ queryKey: ['saves'], queryFn: coreApi.listSaves });
}

/**
 * Queues a command; on success every game query is refreshed.
 *
 * @remarks
 * A rejected command leaves the queue unchanged; the mutation's `error` is
 * the core's `AppError`.
 */
export function useSubmitCommand() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: (command: Command) => coreApi.submitCommand(command),
    onSuccess: () => invalidateGame(client),
  });
}

/** Undo, redo and clear of the pending queue. */
export function usePendingActions() {
  const client = useQueryClient();
  const refresh = () => invalidateGame(client);
  return {
    undo: useMutation({ mutationFn: coreApi.undo, onSuccess: refresh }),
    redo: useMutation({ mutationFn: coreApi.redo, onSuccess: refresh }),
    clear: useMutation({ mutationFn: coreApi.clearPending, onSuccess: refresh }),
  };
}

/**
 * Estimates next month with and without a command, against the queue.
 *
 * @param command - The change to estimate; `null` disables the query.
 * @param route - Route to report on; omit for the route an `open_route` creates.
 * @remarks
 * Keeps showing the previous estimate while a new one loads, so sliders do
 * not flicker. Pass a debounced command.
 */
export function useEstimate(command: Command | null, route?: RouteId) {
  return useQuery({
    queryKey: [GAME_KEY, 'estimate', command, route ?? null],
    queryFn: () => coreApi.estimate(command as Command, route),
    enabled: command !== null,
    placeholderData: keepPreviousData,
  });
}

/**
 * Ends the turn, reporting stage progress to the UI store, then opens the
 * monthly report.
 */
export function useEndTurn() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async () => {
      const { setTurnProgress } = useUiStore.getState();
      setTurnProgress({ stage: 'commands', number: 1, count: 10 });
      const unlisten = await coreApi.onTurnProgress(setTurnProgress);
      try {
        return await coreApi.endTurn();
      } finally {
        unlisten();
        setTurnProgress(null);
      }
    },
    onSuccess: async () => {
      await invalidateGame(client);
      void client.invalidateQueries({ queryKey: ['saves'] });
      const { setReportIndex, setScreen } = useUiStore.getState();
      setReportIndex(null);
      setScreen('report');
    },
  });
}

/** How a game is started: a new game from a scenario, or a save file. */
export type GameStart =
  | { kind: 'new'; scenario: string; choices: StartChoices; wantsTour: boolean }
  | { kind: 'load'; fileName: string };

/**
 * Starts or loads a game, drops every cached game query and opens the shell.
 *
 * @remarks
 * When a load drops queued commands that no longer apply, a notice says how many.
 */
export function useStartGame() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: async (start: GameStart) => {
      if (start.kind === 'new') {
        await coreApi.newGame(start.scenario, start.choices);
        return 0;
      }
      const result = await coreApi.loadGame(start.fileName);
      return result.droppedCommands;
    },
    onSuccess: (droppedCommands, start) => {
      client.removeQueries({ queryKey: [GAME_KEY] });
      const { enterGame, showNotice, startTour } = useUiStore.getState();
      enterGame();
      if (start.kind === 'new' && start.wantsTour) {
        startTour();
      }
      if (droppedCommands > 0) {
        showNotice(i18n.t('game:droppedCommands', { count: droppedCommands }));
      }
    },
  });
}
