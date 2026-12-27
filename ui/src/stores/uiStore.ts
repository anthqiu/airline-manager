import { create } from 'zustand';
import type { AirportId } from '../bindings/AirportId';
import type { RouteId } from '../bindings/RouteId';
import type { TurnProgress } from '../bindings/TurnProgress';
import { FIRST_TOPIC, type ManualTopicId } from '../features/manual/manualTopics';
import { TOUR_STEPS } from '../features/tour/tourSteps';
import { rememberTourSeen } from '../services/tourMemory';

/**
 * Most airports the map pick holds. The core's own limit (`maxStops` of the
 * route planner) can be lower; the planner then reports the problem.
 */
export const MAX_PICKED_AIRPORTS = 6;

/** Screens of the game shell. */
export type GameScreen =
  | 'map'
  | 'routes'
  | 'fleet'
  | 'schedule'
  | 'hubs'
  | 'slots'
  | 'service'
  | 'vps'
  | 'property'
  | 'competitors'
  | 'report'
  | 'economy'
  | 'finance';

/**
 * What a click on the map does: `info` shows the airport's or route's
 * details; `plan` picks airports as the stops of a new route.
 */
export type MapMode = 'info' | 'plan';

/**
 * What the map shows: `airports` their traffic and demand, `routes` the route
 * network, `flights` the aircraft in the air by the weekly schedule.
 */
export type MapLayer = 'airports' | 'routes' | 'flights';

/** The map camera, kept so the map returns to it after another screen. */
export type MapView = {
  /** Longitude and latitude of the centre, in degrees. */
  center: [number, number];
  /** Zoom level. */
  zoom: number;
  /** Rotation from north, in degrees. */
  bearing: number;
  /** Tilt, in degrees. */
  pitch: number;
};

/**
 * How fares are shown where both work: `level` as a percentage of the
 * suggested fare, `fare` as money.
 */
export type FareView = 'level' | 'fare';

/** UI-only state: navigation and selections. No game data lives here. */
export type UiState = {
  /** Whether a game is in progress (the shell is shown instead of the start screen). */
  isInGame: boolean;
  /** The active screen of the shell. */
  screen: GameScreen;
  /** Route selected on the routes screen. */
  selectedRoute: RouteId | null;
  /** Airports picked on the map, in click order: the stops of a planned route. */
  pickedAirports: AirportId[];
  /** Progress of the turn being settled, or `null` when no turn is running. */
  turnProgress: TurnProgress | null;
  /** Index of the report shown on the report screen; `null` for the latest. */
  reportIndex: number | null;
  /** A short message shown as a toast, or `null`. */
  notice: string | null;
  /** Topic the manual is open at, or `null` while it is closed. */
  manualTopic: ManualTopicId | null;
  /** Opens the manual at a topic, by default the one last read, else the first. */
  openManual: (topic?: ManualTopicId) => void;
  /** Closes the manual. */
  closeManual: () => void;
  /** Topic last read, so the manual reopens there. */
  lastManualTopic: ManualTopicId;
  /** Index of the quick tour's current step, or `null` when it is not running. */
  tourStep: number | null;
  /** Starts the quick tour from its first step and closes the manual. */
  startTour: () => void;
  /** Goes to a step of the quick tour and opens the step's screen. */
  goToTourStep: (index: number) => void;
  /** Ends the quick tour and remembers that the player has seen it. */
  endTour: () => void;
  /** Whether the map draws other airlines' routes. */
  isShowingRivals: boolean;
  /** What a click on the map does. */
  mapMode: MapMode;
  /** What the map shows. */
  mapLayer: MapLayer;
  /** Switches what the map shows; live flights cannot be planned on, so they clear the pick. */
  setMapLayer: (layer: MapLayer) => void;
  /** Whether live flights include other airlines'. */
  isShowingRivalFlights: boolean;
  /** Shows or hides other airlines' live flights. */
  setShowingRivalFlights: (isShowing: boolean) => void;
  /** The map camera as last left, or `null` before the map was moved. */
  mapView: MapView | null;
  /** Remembers the map camera. */
  setMapView: (view: MapView) => void;
  /** How fares are shown in the route popup. */
  fareView: FareView;
  /** Switches how fares are shown. */
  setFareView: (view: FareView) => void;
  /** Switches the map mode; leaving plan mode clears the pick. */
  setMapMode: (mode: MapMode) => void;
  /** Shows or hides other airlines' routes on the map. */
  setShowingRivals: (isShowing: boolean) => void;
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
  /**
   * Adds an airport as the next stop of the map pick. Picking the last stop
   * again removes it; picking an earlier stop, or a full pick, starts over.
   */
  pickAirport: (airport: AirportId) => void;
  /** Removes one stop from the map pick. */
  removePick: (index: number) => void;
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
  notice: null,
  manualTopic: null,
  lastManualTopic: FIRST_TOPIC,
  openManual: (topic) =>
    set((state) => {
      const shown = topic ?? state.lastManualTopic;
      return { manualTopic: shown, lastManualTopic: shown };
    }),
  closeManual: () => set({ manualTopic: null }),
  tourStep: null,
  startTour: () => set({ tourStep: 0, screen: TOUR_STEPS[0].screen, manualTopic: null }),
  goToTourStep: (index) => {
    const step = TOUR_STEPS[index];
    if (step) {
      set({ tourStep: index, screen: step.screen });
    }
  },
  endTour: () => {
    rememberTourSeen();
    set({ tourStep: null });
  },
  isShowingRivals: false,
  mapMode: 'info',
  mapLayer: 'routes',
  setMapLayer: (mapLayer) =>
    set(mapLayer === 'flights' ? { mapLayer, mapMode: 'info', pickedAirports: [] } : { mapLayer }),
  isShowingRivalFlights: true,
  setShowingRivalFlights: (isShowingRivalFlights) => set({ isShowingRivalFlights }),
  mapView: null,
  setMapView: (mapView) => set({ mapView }),
  fareView: 'level',
  setFareView: (fareView) => set({ fareView }),
  setMapMode: (mapMode) =>
    set((state) => ({
      mapMode,
      pickedAirports: mapMode === 'plan' ? state.pickedAirports : [],
    })),
  setShowingRivals: (isShowingRivals) => set({ isShowingRivals }),
  showNotice: (notice) => set({ notice }),
  dismissNotice: () => set({ notice: null }),
  enterGame: (screen = 'map') =>
    set({
      isInGame: true,
      screen,
      selectedRoute: null,
      pickedAirports: [],
      reportIndex: null,
      mapView: null,
      tourStep: null,
    }),
  leaveGame: () => set({ isInGame: false, tourStep: null }),
  setScreen: (screen) => set({ screen }),
  openRoute: (route) => set({ screen: 'routes', selectedRoute: route }),
  pickAirport: (airport) =>
    set((state) => {
      const picked = state.pickedAirports;
      if (picked[picked.length - 1] === airport) {
        return { pickedAirports: picked.slice(0, -1) };
      }
      if (picked.length >= MAX_PICKED_AIRPORTS || picked.includes(airport)) {
        return { pickedAirports: [airport] };
      }
      return { pickedAirports: [...picked, airport] };
    }),
  removePick: (index) =>
    set((state) => ({ pickedAirports: state.pickedAirports.filter((_, i) => i !== index) })),
  clearPick: () => set({ pickedAirports: [] }),
  setTurnProgress: (turnProgress) => set({ turnProgress }),
  setReportIndex: (reportIndex) => set({ reportIndex }),
}));
