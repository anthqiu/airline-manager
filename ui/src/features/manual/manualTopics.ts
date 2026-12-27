import type { GameScreen } from '../../stores/uiStore';

/**
 * Chapters of the manual and their topics, in reading order. The text of a
 * topic is `manual:topics.<id>` in the locale files.
 */
export const MANUAL_CHAPTERS = [
  { id: 'basics', topics: ['turns', 'first_steps', 'estimates', 'report', 'saves'] },
  {
    id: 'network',
    topics: [
      'map_views',
      'routes',
      'demand',
      'fares',
      'discounts',
      'overbooking',
      'service',
      'schedule',
      'seasonal_schedules',
      'hubs',
      'waves',
      'slots',
    ],
  },
  { id: 'fleet', topics: ['acquiring', 'cabins', 'maintenance', 'storage', 'delays'] },
  { id: 'world', topics: ['economy', 'seasons', 'events', 'competitors'] },
  { id: 'company', topics: ['finance', 'reputation', 'property', 'vps'] },
  {
    id: 'troubleshooting',
    topics: [
      'fix_schedule',
      'fix_range',
      'fix_slots',
      'fix_open_route',
      'fix_cash',
      'fix_aircraft',
      'fix_losses',
      'fix_empty_seats',
      'fix_punctuality',
      'fix_saves',
    ],
  },
] as const;

/** Identifies one topic of the manual. */
export type ManualTopicId = (typeof MANUAL_CHAPTERS)[number]['topics'][number];

/** Every topic, in reading order. */
export const MANUAL_TOPICS: readonly ManualTopicId[] = MANUAL_CHAPTERS.flatMap((c) => c.topics);

/** The topic shown when the manual is opened without one. */
export const FIRST_TOPIC: ManualTopicId = 'turns';

/** Where a topic leads: the screen it is about and the topics to read next. */
export type ManualTopicLinks = {
  /** Screen the topic is about, if there is one. */
  screen?: GameScreen;
  /** Related topics. */
  related: readonly ManualTopicId[];
};

/** Links of every topic. */
export const TOPIC_LINKS: Record<ManualTopicId, ManualTopicLinks> = {
  turns: { related: ['first_steps', 'report', 'saves'] },
  first_steps: { screen: 'fleet', related: ['acquiring', 'routes', 'schedule'] },
  estimates: { related: ['demand', 'fix_losses'] },
  report: { screen: 'report', related: ['fix_losses', 'finance', 'reputation'] },
  saves: { related: ['turns', 'fix_saves'] },
  map_views: { screen: 'map', related: ['routes', 'demand', 'schedule'] },
  routes: { screen: 'map', related: ['map_views', 'demand', 'hubs', 'fix_open_route'] },
  demand: { screen: 'map', related: ['fares', 'seasons', 'economy', 'reputation'] },
  fares: { screen: 'routes', related: ['discounts', 'demand', 'fix_empty_seats'] },
  discounts: { screen: 'routes', related: ['fares', 'overbooking', 'seasons'] },
  overbooking: { screen: 'routes', related: ['discounts', 'reputation'] },
  service: { screen: 'service', related: ['reputation', 'demand', 'cabins'] },
  schedule: { screen: 'schedule', related: ['fix_schedule', 'delays', 'waves', 'map_views'] },
  seasonal_schedules: { screen: 'routes', related: ['seasons', 'slots', 'storage'] },
  hubs: { screen: 'hubs', related: ['waves', 'routes'] },
  waves: { screen: 'hubs', related: ['hubs', 'schedule', 'fix_schedule'] },
  slots: { screen: 'slots', related: ['fix_slots', 'seasonal_schedules'] },
  acquiring: { screen: 'fleet', related: ['cabins', 'finance', 'storage'] },
  cabins: { screen: 'fleet', related: ['acquiring', 'schedule', 'service'] },
  maintenance: { screen: 'fleet', related: ['storage', 'fix_schedule', 'seasons'] },
  storage: { screen: 'fleet', related: ['maintenance', 'seasons', 'economy'] },
  delays: { screen: 'schedule', related: ['fix_punctuality', 'reputation', 'events'] },
  economy: { screen: 'economy', related: ['seasons', 'events', 'finance'] },
  seasons: { screen: 'economy', related: ['seasonal_schedules', 'discounts', 'storage'] },
  events: { screen: 'economy', related: ['economy', 'delays'] },
  competitors: { screen: 'competitors', related: ['vps', 'demand'] },
  finance: { screen: 'finance', related: ['fix_cash', 'acquiring'] },
  reputation: { screen: 'finance', related: ['service', 'delays', 'overbooking'] },
  property: { screen: 'property', related: ['demand', 'finance', 'vps'] },
  vps: { screen: 'vps', related: ['competitors', 'turns'] },
  fix_schedule: { screen: 'schedule', related: ['schedule', 'maintenance', 'cabins', 'waves'] },
  fix_range: { screen: 'fleet', related: ['cabins', 'routes', 'acquiring'] },
  fix_slots: { screen: 'slots', related: ['slots', 'seasonal_schedules'] },
  fix_open_route: { screen: 'map', related: ['routes', 'fix_schedule', 'fix_range'] },
  fix_cash: { screen: 'finance', related: ['finance', 'fix_losses', 'storage'] },
  fix_aircraft: { screen: 'fleet', related: ['acquiring', 'maintenance', 'storage'] },
  fix_losses: { screen: 'routes', related: ['fix_empty_seats', 'fares', 'estimates'] },
  fix_empty_seats: { screen: 'routes', related: ['fares', 'discounts', 'demand', 'hubs'] },
  fix_punctuality: { screen: 'schedule', related: ['delays', 'events', 'schedule'] },
  fix_saves: { related: ['saves'] },
};
