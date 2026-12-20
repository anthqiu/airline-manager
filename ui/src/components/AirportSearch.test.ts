import { describe, expect, it } from 'vitest';
import type { AirportInfo } from '../bindings/AirportInfo';
import { findAirports } from './AirportSearch';

function airport(id: number, iataCode: string, name: string, cityName: string): AirportInfo {
  return {
    id,
    iataCode,
    name,
    municipality: cityName,
    isoCountry: 'XX',
    lonDeg: 0,
    latDeg: 0,
    city: id,
    cityName,
    cityPopulationThousands: 100,
    size: 'large',
    trafficRank: id + 1,
    tier: 'world_top',
  };
}

const AIRPORTS = [
  airport(0, 'LHR', 'Heathrow', 'London'),
  airport(1, 'LCY', 'London City', 'London'),
  airport(2, 'CTU', 'Shuangliu', 'Chengdu'),
];

describe('findAirports', () => {
  it('puts an exact code first', () => {
    expect(findAirports(AIRPORTS, 'lcy').map((a) => a.iataCode)).toEqual(['LCY']);
    expect(findAirports(AIRPORTS, 'london').map((a) => a.iataCode)).toEqual(['LHR', 'LCY']);
  });

  it('matches code prefixes, names and cities', () => {
    expect(findAirports(AIRPORTS, 'l').map((a) => a.iataCode)).toEqual(['LHR', 'LCY', 'CTU']);
    expect(findAirports(AIRPORTS, 'chengdu').map((a) => a.iataCode)).toEqual(['CTU']);
    expect(findAirports(AIRPORTS, '  ')).toEqual([]);
  });
});
