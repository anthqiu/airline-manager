import { describe, expect, it } from 'vitest';
import type { RouteNetwork } from '../../bindings/RouteNetwork';
import { routeNetworkToGeoJson } from './routeNetworkToGeoJson';

const network: RouteNetwork = {
  airports: [
    { id: 0, iataCode: 'AAA', name: 'Alpha', lonDeg: 1, latDeg: 2 },
    { id: 3, iataCode: 'BBB', name: 'Beta', lonDeg: 3, latDeg: 4 },
  ],
  routes: [
    {
      id: 7,
      airline: 0,
      origin: 0,
      destination: 3,
      stops: [0, 3],
      distanceKm: 314,
      pathParts: [
        [
          [1, 2],
          [3, 4],
        ],
      ],
      polarParts: [],
    },
  ],
};

describe('routeNetworkToGeoJson', () => {
  it('keeps the core geometry and resolves airport codes', () => {
    const routes = routeNetworkToGeoJson(network, new Map());
    expect(routes.features).toHaveLength(1);
    expect(routes.features[0].id).toBe(7);
    expect(routes.features[0].geometry.coordinates).toEqual([
      [
        [1, 2],
        [3, 4],
      ],
    ]);
    expect(routes.features[0].properties).toMatchObject({
      origin: 'AAA',
      destination: 'BBB',
      profitState: 'none',
    });
  });

  it('styles routes by frequency and last month profit', () => {
    const routes = routeNetworkToGeoJson(
      network,
      new Map([[7, { weeklyRoundTrips: 14, profitCents: -5 }]]),
    );
    expect(routes.features[0].properties).toMatchObject({
      weeklyRoundTrips: 14,
      profitState: 'loss',
    });
  });
});
