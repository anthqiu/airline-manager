import type { ConfigOption } from '../../bindings/ConfigOption';
import type { RouteAssignment } from '../../bindings/RouteAssignment';

/** Weekly round trips suggested for a configuration added to a route (daily). */
const DEFAULT_WEEKLY_ROUND_TRIPS = 7;

/**
 * The assignment suggested when a configuration is added to a route: daily,
 * or as many round trips as its aircraft still have time for if that is fewer.
 *
 * @param option - The configuration as the core offers it for the route.
 */
export function defaultAssignment(option: ConfigOption): RouteAssignment {
  return {
    config: option.config.config,
    weeklyRoundTrips: Math.max(1, Math.min(DEFAULT_WEEKLY_ROUND_TRIPS, option.spareRoundTrips)),
  };
}

/**
 * Whether the picked configurations have seats in each cabin class (first,
 * business, premium economy, economy), as the core reports their seats.
 *
 * @param assignments - Configurations picked for the route.
 * @param options - Configurations as the core offers them for the route.
 */
export function offeredClasses(
  assignments: RouteAssignment[],
  options: ConfigOption[],
): [boolean, boolean, boolean, boolean] {
  const key = (config: RouteAssignment['config']) => JSON.stringify(config);
  const seats = assignments.flatMap((a) =>
    options.filter((o) => key(o.config.config) === key(a.config)).map((o) => o.config.seats),
  );
  return [0, 1, 2, 3].map((c) => seats.some((s) => s[c] > 0)) as [
    boolean,
    boolean,
    boolean,
    boolean,
  ];
}

/** Why a configuration cannot be added to a route, or `null` if it can. */
export type Unavailability = 'outOfRange' | 'noAircraft' | 'busy' | null;

/**
 * Whether a configuration can be added to a route: its range must cover the
 * longest leg, and its aircraft must have time left for at least one more
 * round trip.
 *
 * @param option - The configuration as the core offers it for the route.
 * @returns Why it cannot be added, or `null` if it can.
 */
export function unavailability(option: ConfigOption): Unavailability {
  if (!option.inRange) return 'outOfRange';
  if (option.available === 0) return 'noAircraft';
  if (option.spareRoundTrips === 0) return 'busy';
  return null;
}
