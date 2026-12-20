import { create } from 'zustand';
import type { AirportId } from '../bindings/AirportId';
import type { RouteId } from '../bindings/RouteId';
import type { TurnProgress } from '../bindings/TurnProgress';

/** Screens of the game shell. */
export type GameScreen = 'map' | 'routes' | 'fleet' | 'schedule' | 'report' | 'finance';

/** UI-only state: navigation and selections. No game data lives here. */
export type UiState = {
  /** Whether a game is in progress (the shell is shown instead of the start screen). */
  isInGame: boolean;
  /** The active screen of the shell. */
  screen: GameScreen;
  /** Route selected on the routes screen. */
  selectedRoute: RouteId | null;
  /** Airports picked on the map, in click order (at most two). */
  pickedAirports: AirportId[];
  /** Progress of the turn being settled, or `null` when no turn is running. */
  turnProgress: TurnProgress | null;
  /** Index of the report shown on the report screen; `null` for the latest. */
  reportIndex: number | null;
  /** Whether the save dialog is open. */
  isSaveDialogOpen: boolean;
  /** A short message shown as a toast, or `null`. */
  notice: string | null;
  /** Opens or closes the save dialog. */
  setSaveDialogOpen: (isOpen: boolean) => void;
  /** Shows a toast. */
  showNotice: (notice: string) => void;
  /** Hides the toast. */
  dismissNotice: () => void;
  /** Enters the game shell on the given screen. */
  enterGame: (screen?: GameScreen) => void;
  /** Returns to the start screen. */
  leaveGame: () => void;
  /** Switches screens. */
  setScreen: (screen: GameScreen) => void;
  /** Selects a route and opens the routes screen. */
  openRoute: (route: RouteId | null) => void;
  /** Adds an airport to the map pick, starting over after two. */
  pickAirport: (airport: AirportId) => void;
  /** Clears the map pick. */
  clearPick: () => void;
  /** Sets the turn progress. */
  setTurnProgress: (progress: TurnProgress | null) => void;
  /** Chooses the report to show. */
  setReportIndex: (index: number | null) => void;
};

/** Store of {@link UiState}. */
export const useUiStore = create<UiState>()((set) => ({
  isInGame: false,
  screen: 'map',
  selectedRoute: null,
  pickedAirports: [],
  turnProgress: null,
  reportIndex: null,
  isSaveDialogOpen: false,
  notice: null,
  setSaveDialogOpen: (isSaveDialogOpen) => set({ isSaveDialogOpen }),
  showNotice: (notice) => set({ notice }),
  dismissNotice: () => set({ notice: null }),
  enterGame: (screen = 'map') =>
    set({ isInGame: true, screen, selectedRoute: null, pickedAirports: [], reportIndex: null }),
  leaveGame: () => set({ isInGame: false, isSaveDialogOpen: false }),
  setScreen: (screen) => set({ screen }),
  openRoute: (route) => set({ screen: 'routes', selectedRoute: route }),
  pickAirport: (airport) =>
    set((state) => {
      const picked = state.pickedAirports;
      if (picked.length >= 2 || picked.includes(airport)) {
        return { pickedAirports: [airport] };
      }
      return { pickedAirports: [...picked, airport] };
    }),
  clearPick: () => set({ pickedAirports: [] }),
  setTurnProgress: (turnProgress) => set({ turnProgress }),
  setReportIndex: (reportIndex) => set({ reportIndex }),
}));
