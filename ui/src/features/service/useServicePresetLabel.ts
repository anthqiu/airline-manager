import { useCallback } from 'react';
import { useTranslation } from 'react-i18next';
import type { ServicePresetId } from '../../bindings/ServicePresetId';
import type { ServicePresetRow } from '../../bindings/ServicePresetRow';
import { useServiceOverview } from '../../hooks/gameQueries';

/** Fallback names of the built-in presets, by ID, while the overview loads. */
const BUILTIN_KEYS = ['low_cost', 'standard', 'premium'];

/**
 * Names the player's service presets: built-in ones in the player's
 * language, their own by the name they gave.
 *
 * @returns A function from preset ID to display name.
 */
export function useServicePresetLabel(): (id: ServicePresetId) => string {
  const { t } = useTranslation('common');
  const overview = useServiceOverview();
  const presets = overview.data?.presets;
  return useCallback(
    (id: ServicePresetId) => {
      const row = presets?.find((p) => p.id === id);
      if (row) {
        return presetName(row, t);
      }
      const key = BUILTIN_KEYS[id];
      return key ? t(`common:servicePreset.${key}`) : `#${id}`;
    },
    [presets, t],
  );
}

/**
 * Display name of one preset row.
 *
 * @param row - The preset.
 * @param t - Translation function.
 */
export function presetName(row: ServicePresetRow, t: (key: string) => string): string {
  return row.builtin ? t(`common:servicePreset.${row.builtin}`) : row.name;
}
