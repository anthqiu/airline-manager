import { beforeEach, describe, expect, it } from 'vitest';
import { MAX_PICKED_AIRPORTS, useUiStore } from './uiStore';

describe('uiStore', () => {
  beforeEach(() => {
    useUiStore.getState().enterGame();
  });

  it('adds stops in click order and starts over when full', () => {
    const { pickAirport } = useUiStore.getState();
    for (let id = 1; id <= MAX_PICKED_AIRPORTS; id++) {
      pickAirport(id);
    }
    expect(useUiStore.getState().pickedAirports).toHaveLength(MAX_PICKED_AIRPORTS);
    pickAirport(99);
    expect(useUiStore.getState().pickedAirports).toEqual([99]);
  });

  it('removes the last stop when it is picked again', () => {
    const { pickAirport } = useUiStore.getState();
    pickAirport(5);
    pickAirport(6);
    pickAirport(6);
    expect(useUiStore.getState().pickedAirports).toEqual([5]);
  });

  it('starts over when an earlier stop is picked again', () => {
    const { pickAirport } = useUiStore.getState();
    pickAirport(5);
    pickAirport(6);
    pickAirport(5);
    expect(useUiStore.getState().pickedAirports).toEqual([5]);
  });

  it('removes a stop by index', () => {
    const { pickAirport, removePick } = useUiStore.getState();
    pickAirport(1);
    pickAirport(2);
    pickAirport(3);
    removePick(1);
    expect(useUiStore.getState().pickedAirports).toEqual([1, 3]);
  });

  it('opens the routes screen on a selected route', () => {
    useUiStore.getState().openRoute(7);
    expect(useUiStore.getState().screen).toBe('routes');
    expect(useUiStore.getState().selectedRoute).toBe(7);
  });
});
