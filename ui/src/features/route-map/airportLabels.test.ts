import { describe, expect, it } from 'vitest';
import type { AirportInfo } from '../../bindings/AirportInfo';
import type { AirportTier } from '../../bindings/AirportTier';
import { LABEL_ZOOM, labelCandidates, placeLabels } from './airportLabels';

function airport(id: number, tier: AirportTier, trafficRank: number): AirportInfo {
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
    cityPopulationThousands: 100,
    size: 'large',
    trafficRank,
    tier,
  };
}

describe('airport labels', () => {
  it('shows busier airports earlier and emphasised airports always', () => {
    const airports = [
      airport(0, 'other', 400),
      airport(1, 'world_major', 150),
      airport(2, 'other', 900),
    ];
    const candidates = labelCandidates(airports, new Map([[2, 'home']]));
    expect(candidates.map((c) => [c.id, c.minZoom])).toEqual([
      [2, 0],
      [1, LABEL_ZOOM.worldMajor],
      [0, LABEL_ZOOM.otherLarge],
    ]);
  });

  it('skips labels that overlap a more important one or are off screen', () => {
    const airports = [
      airport(0, 'world_top', 1),
      airport(1, 'world_top', 2),
      airport(2, 'world_top', 3),
    ];
    const candidates = labelCandidates(airports, new Map());
    const positions = new Map([
      [0, { x: 50, y: 50 }],
      [1, { x: 55, y: 52 }],
      [2, { x: -10, y: 50 }],
    ]);
    const placed = placeLabels(
      candidates,
      LABEL_ZOOM.worldTop,
      (lon) => positions.get(lon) ?? null,
      { width: 100, height: 100 },
      () => 24,
    );
    expect(placed.map((p) => p.candidate.id)).toEqual([0]);
  });
});
