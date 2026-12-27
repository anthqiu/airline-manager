/** The ways to get an aircraft, one subpage each. */
export type AcquireMode = 'new' | 'lease' | 'used';

/** Subpages in tab order. */
export const ACQUIRE_MODES: AcquireMode[] = ['new', 'lease', 'used'];
