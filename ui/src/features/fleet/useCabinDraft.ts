import { useState } from 'react';
import type { AircraftId } from '../../bindings/AircraftId';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CabinLayout } from '../../bindings/CabinLayout';
import type { Retrofits } from '../../bindings/Retrofits';
import { useCabinPreview } from '../../hooks/gameQueries';

/** A cabin layout and retrofits being edited. */
export type CabinDraft = {
  /** The layout; its economy rows are refilled by the core. */
  cabin: CabinLayout;
  /** The retrofits. */
  retrofits: Retrofits;
};

/** No retrofits. */
export const NO_RETROFITS: Retrofits = {
  efficientEngines: false,
  longRangeTank: false,
  wifi: false,
};

/**
 * The suggested preset layout of a type with no retrofits.
 *
 * @param type - The aircraft type from the catalogue.
 */
export function suggestedDraft(type: AircraftTypeInfo): CabinDraft {
  const suggested =
    type.presets.find(
      (p) =>
        p.preset.purpose === type.suggestedPreset.purpose &&
        p.preset.routeClass === type.suggestedPreset.routeClass,
    ) ?? type.presets[0];
  return { cabin: suggested.layout, retrofits: NO_RETROFITS };
}

/**
 * Holds a cabin draft and the core's preview of it.
 *
 * @param type - The aircraft type.
 * @param initial - The starting layout and retrofits.
 * @param aircraft - An aircraft being modified, to price the change.
 * @returns The draft, its setter, the preview, and the layout to send in a
 * command (the previewed one, with economy filled) once it is valid.
 */
export function useCabinDraft(type: AircraftTypeInfo, initial: CabinDraft, aircraft?: AircraftId) {
  const [draft, setDraft] = useState<CabinDraft>(initial);
  const preview = useCabinPreview(type.id, draft.cabin, draft.retrofits, aircraft);
  const data = preview.data;
  const isCurrent = !preview.isPlaceholderData && !preview.isFetching;
  const layout = data && isCurrent && data.problem === null ? data.layout : null;
  return { draft, setDraft, preview, layout };
}
