import { describe, expect, it } from 'vitest';
import type { AirportInfo } from '../../bindings/AirportInfo';
import { LABEL_ZOOM, labelCandidates, placeLabels } from './airportLabels';

function airport(id: number, size: 'large' | 'medium', population: number): AirportInfo {
  return {
    id,
    iataCode: `A${id}`.padEnd(3, 'X'),
    name: `Airport ${id}`,
    municipality: '',
    isoCountry: 'XX',
    lonDeg: id,
    latDeg: 0,
    city: id,
    cityName: `City ${id}`,
    cityPopulationThousands: population,
    size,
  };
}

describe('airport labels', () => {
  it('shows large airports earlier and emphasised airports always', () => {
    const airports = [
      airport(0, 'medium', 9000),
      airport(1, 'large', 100),
      airport(2, 'medium', 1),
    ];
    const candidates = labelCandidates(airports, new Map([[2, 'home']]));
    expect(candidates.map((c) => [c.id, c.minZoom])).toEqual([
      [2, 0],
      [1, LABEL_ZOOM.topZoom],
      [0, LABEL_ZOOM.mediumZoom],
    ]);
  });

  it('skips labels that overlap a more important one or are off screen', () => {
    const airports = [airport(0, 'large', 9000), airport(1, 'large', 100), airport(2, 'large', 1)];
    const candidates = labelCandidates(airports, new Map());
    const positions = new Map([
      [0, { x: 50, y: 50 }],
      [1, { x: 55, y: 52 }],
      [2, { x: -10, y: 50 }],
    ]);
    const placed = placeLabels(
      candidates,
      LABEL_ZOOM.topZoom,
      (lon) => positions.get(lon) ?? null,
      { width: 100, height: 100 },
      () => 24,
    );
    expect(placed.map((p) => p.candidate.id)).toEqual([0]);
  });
});
