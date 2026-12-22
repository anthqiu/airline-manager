import type { TurnEvent } from '../../bindings/TurnEvent';
import type { ManualTopicId } from '../manual/manualTopics';

/** Manual topic for the events that ask something of the player; the others need no help. */
const EVENT_HELP: Partial<Record<TurnEvent['kind'], ManualTopicId>> = {
  trips_not_scheduled: 'fix_schedule',
  rotation_reset: 'schedule',
  check_announced: 'maintenance',
  lease_extended: 'acquiring',
  negative_cash: 'fix_cash',
  bankrupt: 'finance',
  airline_listed: 'competitors',
  slots_lost: 'fix_slots',
  event_started: 'events',
};

/**
 * Finds the manual topic that helps with an event of the monthly report.
 *
 * @param event - The event.
 * @returns The topic, or `null` if the event needs no explanation.
 */
export function eventHelpTopic(event: TurnEvent): ManualTopicId | null {
  return EVENT_HELP[event.kind] ?? null;
}
