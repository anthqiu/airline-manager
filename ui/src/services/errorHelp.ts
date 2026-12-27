import type { AppError } from '../bindings/AppError';
import type { CommandError } from '../bindings/CommandError';
import type { ManualTopicId } from '../features/manual/manualTopics';

/** Manual topic that helps with each rejected command; `null` where the message says it all. */
const COMMAND_HELP: Record<CommandError['kind'], ManualTopicId | null> = {
  unknown_airline: null,
  airline_bankrupt: 'finance',
  unknown_airport: null,
  unknown_aircraft_type: null,
  unknown_route: null,
  unknown_aircraft: null,
  airport_without_city: 'fix_open_route',
  same_city: 'fix_open_route',
  not_a_market: 'fix_open_route',
  stop_count: 'fix_open_route',
  duplicate_route: 'fix_open_route',
  out_of_range: 'fix_range',
  no_assignments: 'fix_open_route',
  duplicate_configuration: 'cabins',
  zero_frequency: null,
  not_enough_aircraft: 'fix_schedule',
  invalid_rotation: 'schedule',
  fare_level_out_of_band: 'fares',
  rate_out_of_range: null,
  lease_too_short: 'acquiring',
  not_in_production: 'acquiring',
  used_age_not_offered: 'acquiring',
  listing_gone: 'acquiring',
  invalid_cabin: 'cabins',
  retrofit_removed: 'cabins',
  nothing_to_modify: null,
  no_aircraft_to_modify: 'fix_aircraft',
  not_modifiable: 'fix_aircraft',
  not_checkable: 'fix_aircraft',
  buffer_too_long: 'schedule',
  not_returnable: 'fix_aircraft',
  not_sellable: 'fix_aircraft',
  not_storable: 'fix_aircraft',
  not_stored: 'fix_aircraft',
  invalid_amount: 'finance',
  not_for_sale: 'competitors',
  no_slots: 'fix_slots',
  too_many_hubs: 'hubs',
  not_a_hub: 'hubs',
  too_many_waves: 'waves',
  home_base_hub: 'hubs',
  unknown_service_preset: null,
  unknown_service_level: null,
  too_many_service_presets: 'service',
  bad_preset_name: null,
  bad_vp_skill: null,
  no_vp: 'vps',
  service_preset_in_use: 'service',
  not_coordinated: 'slots',
  slots_in_use: 'fix_slots',
  unknown_city: null,
  airport_not_served: 'property',
  city_not_served: 'property',
  property_exists: 'property',
  no_property: 'property',
  no_stadium: 'property',
  naming_rights_taken: 'property',
  no_naming_rights: 'property',
  not_enough_cash: 'fix_cash',
};

/**
 * Finds the manual topic that helps with an error thrown by the core.
 *
 * @param error - Whatever the rejected promise produced.
 * @returns The topic, or `null` if the manual has nothing to add.
 */
export function errorHelpTopic(error: unknown): ManualTopicId | null {
  if (typeof error !== 'object' || error === null || !('kind' in error)) {
    return null;
  }
  const appError = error as AppError;
  switch (appError.kind) {
    case 'session':
      if (appError.detail.kind === 'command') {
        return COMMAND_HELP[appError.detail.detail.kind] ?? null;
      }
      return appError.detail.kind === 'game_over' ? 'finance' : null;
    case 'save':
    case 'invalid_save_name':
    case 'not_found':
      return 'fix_saves';
    default:
      return null;
  }
}
