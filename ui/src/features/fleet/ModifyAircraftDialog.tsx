import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { AirlineId } from '../../bindings/AirlineId';
import type { Command } from '../../bindings/Command';
import type { ConfigSummary } from '../../bindings/ConfigSummary';
import type { FleetRow } from '../../bindings/FleetRow';
import type { FleetTerms } from '../../bindings/FleetTerms';
import { Dialog } from '../../components/Dialog';
import { useSubmitCommand } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { formatMoney } from '../../utils/format';
import { CabinEditor } from './CabinEditor';
import { configLabel } from './configLabel';
import { useCabinDraft } from './useCabinDraft';

/** What a modification changes: one aircraft, or every aircraft of a configuration. */
export type ModifyTarget =
  | { kind: 'aircraft'; aircraft: FleetRow }
  | { kind: 'config'; summary: ConfigSummary; airline: AirlineId };

/** Props of {@link ModifyAircraftDialog}. */
export type ModifyAircraftDialogProps = {
  /** The aircraft, or the configuration whose aircraft all change. */
  target: ModifyTarget;
  /** The type from the catalogue. */
  type: AircraftTypeInfo;
  /** Contract terms from the catalogue. */
  terms: FleetTerms;
  /** Closes the dialog. */
  onClose: () => void;
};

/**
 * Refits the cabin and adds retrofits, for one aircraft or for every
 * delivered aircraft of a configuration. Retrofits cannot be removed; the
 * hangar time, if the rules have any, is shown in the hint.
 */
export function ModifyAircraftDialog({ target, type, terms, onClose }: ModifyAircraftDialogProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const submit = useSubmitCommand();
  const view = target.kind === 'aircraft' ? target.aircraft.config : target.summary.config;
  const current = view.config;
  const count = target.kind === 'aircraft' ? 1 : target.summary.modifiable;
  const sample =
    target.kind === 'aircraft' ? target.aircraft.id : (target.summary.sampleAircraft ?? undefined);
  const { draft, setDraft, preview, layout } = useCabinDraft(
    type,
    { cabin: current.cabin, retrofits: current.retrofits },
    sample,
  );
  const retrofits = {
    efficientEngines: draft.retrofits.efficientEngines || current.retrofits.efficientEngines,
    longRangeTank: draft.retrofits.longRangeTank || current.retrofits.longRangeTank,
    wifi: draft.retrofits.wifi || current.retrofits.wifi,
  };
  const isChanged =
    layout !== null &&
    (JSON.stringify(layout) !== JSON.stringify(current.cabin) ||
      JSON.stringify(retrofits) !== JSON.stringify(current.retrofits));
  const pricePerAircraft = preview.data?.modificationPriceCents ?? null;

  const handleSubmit = () => {
    if (!layout) {
      return;
    }
    const command: Command =
      target.kind === 'aircraft'
        ? { type: 'modify_aircraft', aircraft: target.aircraft.id, cabin: layout, retrofits }
        : {
            type: 'modify_configuration',
            airline: target.airline,
            config: current,
            cabin: layout,
            retrofits,
          };
    submit.mutate(command, {
      onSuccess: () => {
        useUiStore
          .getState()
          .showNotice(
            target.kind === 'aircraft'
              ? t('modify.queued', { aircraft: target.aircraft.id })
              : t('modify.allQueued', { count }),
          );
        onClose();
      },
    });
  };

  return (
    <Dialog
      title={
        target.kind === 'aircraft'
          ? t('modify.title', { aircraft: target.aircraft.id, type: type.typeCode })
          : t('modify.allTitle', { count, config: configLabel(view, t) })
      }
      onClose={onClose}
      footer={
        <div className="button-row">
          <button type="button" onClick={onClose}>
            {t('common:cancel')}
          </button>
          <button
            type="button"
            className="primary"
            disabled={!isChanged || submit.isPending}
            onClick={handleSubmit}
          >
            {target.kind === 'aircraft' ? t('modify.submit') : t('modify.all')}
          </button>
        </div>
      }
    >
      <p className="hint">
        {t('modify.current', { config: configLabel(view, t) })}
        <br />
        {terms.retrofits.downtimeTurns > 0
          ? t('modify.hintDowntime', { count: terms.retrofits.downtimeTurns })
          : t('modify.hint')}
        {target.kind === 'config' && isChanged && pricePerAircraft !== null && (
          <>
            <br />
            {t('modify.allHint', {
              count,
              price: formatMoney(pricePerAircraft * count, locale, true),
            })}
          </>
        )}
      </p>
      <CabinEditor
        type={type}
        terms={terms.retrofits}
        draft={draft}
        onChange={setDraft}
        preview={preview.data}
        fitted={current.retrofits}
      />
      {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}
    </Dialog>
  );
}
