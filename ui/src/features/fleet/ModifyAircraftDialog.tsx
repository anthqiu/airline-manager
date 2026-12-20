import { useTranslation } from 'react-i18next';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { FleetRow } from '../../bindings/FleetRow';
import type { FleetTerms } from '../../bindings/FleetTerms';
import { Dialog } from '../../components/Dialog';
import { useSubmitCommand } from '../../hooks/gameQueries';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { CabinEditor } from './CabinEditor';
import { configLabel } from './configLabel';
import { useCabinDraft } from './useCabinDraft';

/** Props of {@link ModifyAircraftDialog}. */
export type ModifyAircraftDialogProps = {
  /** The aircraft to change. */
  aircraft: FleetRow;
  /** Its type from the catalogue. */
  type: AircraftTypeInfo;
  /** Contract terms from the catalogue. */
  terms: FleetTerms;
  /** Closes the dialog. */
  onClose: () => void;
};

/**
 * Refits the cabin of an aircraft and adds retrofits. The aircraft is out
 * of service while it is in the hangar; retrofits cannot be removed.
 */
export function ModifyAircraftDialog({
  aircraft,
  type,
  terms,
  onClose,
}: ModifyAircraftDialogProps) {
  const { t } = useTranslation('fleet');
  const submit = useSubmitCommand();
  const current = aircraft.config.config;
  const { draft, setDraft, preview, layout } = useCabinDraft(
    type,
    { cabin: current.cabin, retrofits: current.retrofits },
    aircraft.id,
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

  const handleSubmit = () => {
    if (!layout) {
      return;
    }
    submit.mutate(
      { type: 'modify_aircraft', aircraft: aircraft.id, cabin: layout, retrofits },
      {
        onSuccess: () => {
          useUiStore.getState().showNotice(t('modify.queued', { aircraft: aircraft.id }));
          onClose();
        },
      },
    );
  };

  return (
    <Dialog
      title={t('modify.title', { aircraft: aircraft.id, type: type.typeCode })}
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
            {t('modify.submit')}
          </button>
        </div>
      }
    >
      <p className="hint">
        {t('modify.current', { config: configLabel(aircraft.config, t) })}
        <br />
        {t('modify.hint', { count: terms.retrofits.downtimeTurns })}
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
