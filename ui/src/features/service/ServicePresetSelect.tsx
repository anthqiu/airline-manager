import { useTranslation } from 'react-i18next';
import type { ServicePresetId } from '../../bindings/ServicePresetId';
import { useServiceOverview } from '../../hooks/gameQueries';
import { useServicePresetLabel } from './useServicePresetLabel';

/** Props of {@link ServicePresetSelect}. */
export type ServicePresetSelectProps = {
  /** The chosen preset. */
  value: ServicePresetId;
  /** Called with the preset the player picks. */
  onChange: (preset: ServicePresetId) => void;
  /** Whether the select is disabled. */
  disabled?: boolean;
  /** Accessible name, when no label wraps the select. */
  ariaLabel?: string;
};

/**
 * A select over the player's service presets (built-in and their own),
 * each with its service score.
 */
export function ServicePresetSelect({
  value,
  onChange,
  disabled,
  ariaLabel,
}: ServicePresetSelectProps) {
  const { t } = useTranslation('service');
  const overview = useServiceOverview();
  const label = useServicePresetLabel();
  const presets = overview.data?.presets ?? [];
  const ids = presets.some((p) => p.id === value)
    ? presets.map((p) => p.id)
    : [value, ...presets.map((p) => p.id)];
  return (
    <select
      value={value}
      disabled={disabled}
      aria-label={ariaLabel}
      onChange={(event) => onChange(Number(event.target.value))}
    >
      {ids.map((id) => {
        const row = presets.find((p) => p.id === id);
        return (
          <option key={id} value={id}>
            {row ? t('optionWithScore', { name: label(id), score: row.effect.score }) : label(id)}
          </option>
        );
      })}
    </select>
  );
}
