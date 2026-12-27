import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CabinPreview } from '../../bindings/CabinPreview';
import type { RetrofitTerms } from '../../bindings/RetrofitTerms';
import { HelpButton } from '../../components/HelpButton';
import { useFleetConfigs } from '../../hooks/gameQueries';
import { CabinEditor } from './CabinEditor';
import { configKey, configLabel } from './configLabel';
import { type CabinDraft, suggestedDraft } from './useCabinDraft';

/** Props of {@link CabinSection}. */
export type CabinSectionProps = {
  /** The aircraft type. */
  type: AircraftTypeInfo;
  /** Retrofit effects from the catalogue terms. */
  terms: RetrofitTerms;
  /** The layout and retrofits being edited. */
  draft: CabinDraft;
  /** Called with a changed draft. */
  onChange: (draft: CabinDraft) => void;
  /** The core's preview of the draft, once loaded. */
  preview: CabinPreview | undefined;
};

/**
 * The cabin part of an order: the editor, and a choice of the
 * configurations of this type already in the fleet to order more of the same.
 */
export function CabinSection({ type, terms, draft, onChange, preview }: CabinSectionProps) {
  const { t } = useTranslation('fleet');
  const fleetConfigs = (useFleetConfigs().data ?? []).filter(
    (c) => c.config.config.aircraftType === type.id,
  );
  return (
    <>
      <h4>
        {t('cabin.title')} <HelpButton topic="cabins" />
      </h4>
      {fleetConfigs.length > 0 && (
        <label className="field">
          <span>{t('order.startFrom')}</span>
          <select
            value=""
            onChange={(event) => {
              const picked = fleetConfigs.find((c) => configKey(c.config) === event.target.value);
              onChange(
                picked
                  ? { cabin: picked.config.config.cabin, retrofits: picked.config.config.retrofits }
                  : suggestedDraft(type),
              );
            }}
          >
            <option value="" disabled>
              {t('order.startPick')}
            </option>
            <option value="suggested">{t('order.startSuggested')}</option>
            {fleetConfigs.map((c) => (
              <option key={configKey(c.config)} value={configKey(c.config)}>
                {t('order.startConfig', { config: configLabel(c.config, t) })}
              </option>
            ))}
          </select>
        </label>
      )}
      <CabinEditor type={type} terms={terms} draft={draft} onChange={onChange} preview={preview} />
    </>
  );
}
