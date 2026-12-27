import { describe, expect, it } from 'vitest';
import type { FlightSchedule } from '../../bindings/FlightSchedule';
import type { ScheduledFlight } from '../../bindings/ScheduledFlight';
import {
  airborneFraction,
  airportFlights,
  countAirborne,
  flightPoints,
  nextRows,
  pointAlong,
} from './flightPosition';

function flight(departure: number, block: number, isReversed = false): ScheduledFlight {
  return {
    airline: 0,
    aircraft: 1,
    route: 1,
    path: 0,
    isReversed,
    departureMinute: departure,
    takeoffMinute: departure + 10,
    landingMinute: departure + block - 10,
    arrivalMinute: departure + block,
    aircraftTypeCode: 'A320',
    seats: 180,
  };
}

const PATHS: FlightSchedule['paths'] = [
  {
    from: 3,
    to: 7,
    distanceKm: 3336,
    points: [
      [0, 0],
      [10, 0],
      [20, 0],
      [30, 0],
    ],
  },
];

describe('airborneFraction', () => {
  it('runs from take-off to landing', () => {
    const f = flight(100, 120);
    expect(airborneFraction(f, 105)).toBeNull();
    expect(airborneFraction(f, 110)).toBe(0);
    expect(airborneFraction(f, 160)).toBe(0.5);
    expect(airborneFraction(f, 210)).toBeNull();
  });

  it('finds a flight over Sunday midnight on both sides of it', () => {
    const f = flight(10000, 220);
    expect(airborneFraction(f, 10070)).toBeCloseTo(0.3);
    expect(airborneFraction(f, 30)).toBeCloseTo(0.5);
    expect(countAirborne([f, flight(500, 60)], 30)).toBe(1);
  });
});

describe('pointAlong', () => {
  it('interpolates between evenly spaced points', () => {
    const [lon, lat] = pointAlong(PATHS[0].points, 0.5);
    expect(lon).toBeCloseTo(15);
    expect(lat).toBeCloseTo(0);
    expect(pointAlong(PATHS[0].points, 1)[0]).toBeCloseTo(30);
  });

  it('crosses the pole instead of circling it', () => {
    const [, lat] = pointAlong(
      [
        [0, 89.5],
        [180, 89.5],
      ],
      0.5,
    );
    expect(lat).toBeCloseTo(90);
  });

  it('follows a return flight backwards', () => {
    expect(pointAlong(flightPoints(flight(0, 60, true), PATHS), 0)[0]).toBeCloseTo(30);
  });
});

describe('airport boards', () => {
  const schedule: FlightSchedule = {
    paths: PATHS,
    flights: [flight(100, 120), flight(400, 120, true), flight(9000, 120)],
  };

  it('splits flights into departures and arrivals', () => {
    const board = airportFlights(schedule, 3);
    expect(board.departures.map((r) => r.minute)).toEqual([100, 9000]);
    expect(board.arrivals.map((r) => [r.minute, r.other])).toEqual([[520, 7]]);
  });

  it('continues into the next week', () => {
    const { departures } = airportFlights(schedule, 3);
    expect(nextRows(departures, 200, 5).map((r) => r.minute)).toEqual([9000, 100]);
    expect(nextRows(departures, 9500, 1).map((r) => r.minute)).toEqual([100]);
  });
});
