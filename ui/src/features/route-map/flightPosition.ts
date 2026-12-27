import type { AirportId } from '../../bindings/AirportId';
import type { FlightPath } from '../../bindings/FlightPath';
import type { FlightSchedule } from '../../bindings/FlightSchedule';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import { WEEK_MINUTES, wrapWeek } from '../../stores/flightClockStore';

/**
 * Where scheduled flights are at a minute of the week. The core sends the
 * times and paths; this only interpolates between them for display.
 */

/**
 * Identifies a flight across refetches: its aircraft and departure time.
 *
 * @returns A key such as "12-3450".
 */
export function flightKey(flight: Pick<ScheduledFlight, 'aircraft' | 'departureMinute'>): string {
  return `${flight.aircraft}-${flight.departureMinute}`;
}

/**
 * How much of the way between take-off and landing a flight has flown.
 *
 * @param minute - Minute of the week; flights that pass Sunday midnight are
 *   also found early on Monday.
 * @returns 0 at take-off up to 1 at landing, or `null` while not in the air.
 */
export function airborneFraction(
  flight: Pick<ScheduledFlight, 'takeoffMinute' | 'landingMinute'>,
  minute: number,
): number | null {
  const { takeoffMinute, landingMinute } = flight;
  for (const at of [minute, minute + WEEK_MINUTES]) {
    if (at >= takeoffMinute && at < landingMinute) {
      return (at - takeoffMinute) / (landingMinute - takeoffMinute);
    }
  }
  return null;
}

/** Counts the flights in the air at a minute of the week. */
export function countAirborne(flights: ScheduledFlight[], minute: number): number {
  let count = 0;
  for (const flight of flights) {
    if (airborneFraction(flight, minute) !== null) {
      count += 1;
    }
  }
  return count;
}

/** The airports a flight leaves from and flies to. */
export function flightEnds(
  flight: ScheduledFlight,
  paths: FlightPath[],
): { from: AirportId; to: AirportId } {
  const { from, to } = paths[flight.path];
  return flight.isReversed ? { from: to, to: from } : { from, to };
}

/** Points of a flight's path in flying order, as `[lon, lat]`. */
export function flightPoints(flight: ScheduledFlight, paths: FlightPath[]): [number, number][] {
  const { points } = paths[flight.path];
  return flight.isReversed ? [...points].reverse() : points;
}

/**
 * The point at a fraction of a path.
 *
 * @remarks
 * The points are evenly spaced, so the fraction gives the segment directly.
 * Within it the point is interpolated on the sphere, because longitudes swing
 * too fast near the poles.
 *
 * @param points - Evenly spaced `[lon, lat]` points, at least two.
 * @param fraction - 0 at the first point, 1 at the last.
 * @returns `[lon, lat]` in degrees.
 */
export function pointAlong(points: [number, number][], fraction: number): [number, number] {
  const position = Math.min(1, Math.max(0, fraction)) * (points.length - 1);
  const index = Math.min(points.length - 2, Math.floor(position));
  const t = position - index;
  const a = toVector(points[index]);
  const b = toVector(points[index + 1]);
  const [x, y, z] = [0, 1, 2].map((i) => a[i] * (1 - t) + b[i] * t);
  const degrees = 180 / Math.PI;
  return [Math.atan2(y, x) * degrees, Math.atan2(z, Math.hypot(x, y)) * degrees];
}

function toVector([lon, lat]: [number, number]): [number, number, number] {
  const radians = Math.PI / 180;
  const flat = Math.cos(lat * radians);
  return [flat * Math.cos(lon * radians), flat * Math.sin(lon * radians), Math.sin(lat * radians)];
}

/** One line of an airport's departure or arrival board. */
export type BoardRow = {
  /** The flight. */
  flight: ScheduledFlight;
  /** The airport at the other end. */
  other: AirportId;
  /** Departure or arrival time here. Unit: minutes from Monday 00:00 UTC, within the week. */
  minute: number;
};

/** Every flight of the week that leaves from or arrives at one airport. */
export type AirportFlights = { departures: BoardRow[]; arrivals: BoardRow[] };

/**
 * Collects the flights of one airport, each list by time.
 *
 * @param schedule - The week's flights.
 * @param airport - The airport.
 */
export function airportFlights(schedule: FlightSchedule, airport: AirportId): AirportFlights {
  const result: AirportFlights = { departures: [], arrivals: [] };
  for (const flight of schedule.flights) {
    const { from, to } = flightEnds(flight, schedule.paths);
    if (from === airport) {
      result.departures.push({ flight, other: to, minute: wrapWeek(flight.departureMinute) });
    } else if (to === airport) {
      result.arrivals.push({ flight, other: from, minute: wrapWeek(flight.arrivalMinute) });
    }
  }
  result.departures.sort((a, b) => a.minute - b.minute);
  result.arrivals.sort((a, b) => a.minute - b.minute);
  return result;
}

/**
 * The next rows of a board from a minute on, continuing into the next week.
 *
 * @param rows - Rows by time.
 * @param minute - Minute of the week shown.
 * @param count - Most rows returned.
 */
export function nextRows(rows: BoardRow[], minute: number, count: number): BoardRow[] {
  const start = rows.findIndex((row) => row.minute >= minute);
  const ordered = start < 0 ? rows : [...rows.slice(start), ...rows.slice(0, start)];
  return ordered.slice(0, count);
}
