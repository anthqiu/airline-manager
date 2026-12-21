import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';

/** The three ways to get an aircraft, one subpage each. */
export type AcquireMode = 'new' | 'used' | 'lease';

/** Subpages in tab order. */
export const ACQUIRE_MODES: AcquireMode[] = ['new', 'used', 'lease'];

/**
 * Whether a type can be had on a subpage: new aircraft only while the type
 * is built, used aircraft when the core offers some age, leases either way.
 */
export function isOffered(type: AircraftTypeInfo, mode: AcquireMode): boolean {
  switch (mode) {
    case 'new':
      return type.inProduction;
    case 'used':
      return type.usedOffers.length > 0;
    case 'lease':
      return type.inProduction || type.usedOffers.length > 0;
  }
}

/**
 * Ages offered on a subpage, in years; 0 is a new aircraft.
 *
 * @param type - The aircraft type.
 * @param mode - The subpage.
 */
export function offeredAges(type: AircraftTypeInfo, mode: AcquireMode): number[] {
  const used = type.usedOffers.map((offer) => offer.ageYears);
  switch (mode) {
    case 'new':
      return [0];
    case 'used':
      return used;
    case 'lease':
      return type.inProduction ? [0, ...used] : used;
  }
}
