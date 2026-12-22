import type { GameScreen } from '../../stores/uiStore';
import type { ManualTopicId } from '../manual/manualTopics';

/** One card of the quick tour. Its text is `tour:steps.<id>` in the locale files. */
export type TourStep = {
  /** Key of the text. */
  id: string;
  /** Screen the step opens. */
  screen: GameScreen;
  /**
   * The `data-tour` value of the element to outline; by default the
   * screen's button in the navigation.
   */
  target?: string;
  /** Manual topic behind "Read more". */
  topic: ManualTopicId;
};

/** The quick tour: first the monthly loop, then the systems that build on it. */
export const TOUR_STEPS: readonly TourStep[] = [
  { id: 'turns', screen: 'map', target: 'end-turn', topic: 'turns' },
  { id: 'map', screen: 'map', target: 'map-panel', topic: 'routes' },
  { id: 'fleet', screen: 'fleet', target: 'acquire', topic: 'acquiring' },
  { id: 'routes', screen: 'routes', topic: 'fares' },
  { id: 'schedule', screen: 'schedule', topic: 'schedule' },
  { id: 'report', screen: 'report', topic: 'report' },
  { id: 'finance', screen: 'finance', topic: 'finance' },
  { id: 'service', screen: 'service', topic: 'service' },
  { id: 'hubs', screen: 'hubs', topic: 'hubs' },
  { id: 'slots', screen: 'slots', topic: 'slots' },
  { id: 'upkeep', screen: 'fleet', topic: 'maintenance' },
  { id: 'economy', screen: 'economy', topic: 'economy' },
  { id: 'competitors', screen: 'competitors', topic: 'competitors' },
  { id: 'property', screen: 'property', topic: 'property' },
  { id: 'vps', screen: 'vps', topic: 'vps' },
  { id: 'finish', screen: 'map', target: 'manual', topic: 'first_steps' },
];
