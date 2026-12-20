import {
  keepPreviousData,
  type QueryClient,
  useMutation,
  useQuery,
  useQueryClient,
} from '@tanstack/react-query';
import type { AirportId } from '../bindings/AirportId';
import type { Command } from '../bindings/Command';
import type { RouteId } from '../bindings/RouteId';
import type { StartChoices } from '../bindings/StartChoices';
import i18n from '../i18n';
import { coreApi } from '../services/coreApi';
import { notifyInBackground } from '../services/notify';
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

/** The weekly schedule. */
export function useSchedule() {
  return useQuery({ queryKey: [GAME_KEY, 'schedule'], queryFn: coreApi.getSchedule });
}

/** The market between two airports; disabled until both are chosen. */
export function useMarket(origin: AirportId | null, destination: AirportId | null) {
  return useQuery({
    queryKey: [GAME_KEY, 'market', origin, destination],
    queryFn: () => coreApi.getMarket(origin as AirportId, destination as AirportId),
    enabled: origin !== null && destination !== null && origin !== destination,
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

/** Every airport (static). */
export function useAirports() {
  return useQuery({ queryKey: ['airports'], queryFn: coreApi.listAirports, staleTime: Infinity });
}

/** Aircraft types and contract terms (static). */
export function useCatalog() {
  return useQuery({
    queryKey: ['catalog'],
    queryFn: coreApi.getAircraftCatalog,
    staleTime: Infinity,
  });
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
 * monthly report. If the player switched to another app meanwhile, a system
 * notification says the month is done.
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
    onSuccess: async (report) => {
      void notifyInBackground(
        i18n.t('game:notify.turnTitle'),
        i18n.t('game:notify.turnBody', report.date),
      );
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
  { kind: 'new'; scenario: string; choices: StartChoices } | { kind: 'load'; fileName: string };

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
    onSuccess: (droppedCommands) => {
      client.removeQueries({ queryKey: [GAME_KEY] });
      const { enterGame, showNotice } = useUiStore.getState();
      enterGame();
      if (droppedCommands > 0) {
        showNotice(i18n.t('game:droppedCommands', { count: droppedCommands }));
      }
    },
  });
}
