import { beforeEach, describe, expect, it } from 'vitest';
import { useUiStore } from './uiStore';

describe('uiStore', () => {
  beforeEach(() => {
    useUiStore.getState().enterGame();
  });

  it('keeps at most two picked airports and starts over on the third', () => {
    const { pickAirport } = useUiStore.getState();
    pickAirport(1);
    pickAirport(2);
    expect(useUiStore.getState().pickedAirports).toEqual([1, 2]);
    pickAirport(3);
    expect(useUiStore.getState().pickedAirports).toEqual([3]);
  });

  it('starts over when the same airport is picked twice', () => {
    const { pickAirport } = useUiStore.getState();
    pickAirport(5);
    pickAirport(5);
    expect(useUiStore.getState().pickedAirports).toEqual([5]);
  });

  it('opens the routes screen on a selected route', () => {
    useUiStore.getState().openRoute(7);
    expect(useUiStore.getState().screen).toBe('routes');
    expect(useUiStore.getState().selectedRoute).toBe(7);
  });
});
