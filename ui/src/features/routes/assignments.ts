import type { ConfigOption } from '../../bindings/ConfigOption';
import type { RouteAssignment } from '../../bindings/RouteAssignment';

/** Weekly round trips suggested for a configuration added to a route (daily). */
const DEFAULT_WEEKLY_ROUND_TRIPS = 7;

/**
 * The assignment suggested when a configuration is added to a route: daily,
 * or as many round trips as its available aircraft fly if that is fewer.
 *
 * @param option - The configuration as the core offers it for the route.
 */
export function defaultAssignment(option: ConfigOption): RouteAssignment {
  const capacity = option.roundTripsPerAircraftPerWeek * Math.max(1, option.available);
  return {
    config: option.config.config,
    weeklyRoundTrips: Math.max(1, Math.min(DEFAULT_WEEKLY_ROUND_TRIPS, capacity)),
  };
}
