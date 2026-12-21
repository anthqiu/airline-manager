import { type FormEvent, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { Command } from '../../bindings/Command';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import type { MarketInfo } from '../../bindings/MarketInfo';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
import type { ServicePreset } from '../../bindings/ServicePreset';
import { EstimateTable } from '../../components/EstimateTable';
import { FareLevelsEditor, SUGGESTED_LEVELS_BP } from '../../components/FareLevelsEditor';
import { useEstimate, useSubmitCommand } from '../../hooks/gameQueries';
import { useDebouncedValue } from '../../hooks/useDebouncedValue';
import { errorMessage } from '../../services/errorMessage';
import { useUiStore } from '../../stores/uiStore';
import { AssignmentEditor } from '../routes/AssignmentEditor';
import { offeredClasses } from '../routes/assignments';

/** Service presets in the order the form lists them. */
const SERVICE_PRESETS: ServicePreset[] = ['low_cost', 'standard', 'premium'];

/** Props of {@link OpenRouteForm}. */
export type OpenRouteFormProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** The planned route from the core. */
  market: MarketInfo;
  /** Called once the route is queued. */
  onOpened: () => void;
};

/**
 * Form to open a route: the aircraft configurations that fly it and how
 * often, service and fare level, with the core's estimate of next month.
 */
export function OpenRouteForm({ overview, market, onOpened }: OpenRouteFormProps) {
  const { t } = useTranslation('map');
  const submit = useSubmitCommand();
  const showNotice = useUiStore((s) => s.showNotice);
  // No aircraft are preselected: the player picks them from the fleets with spare time.
  const [assignments, setAssignments] = useState<RouteAssignment[]>([]);
  const [fareLevels, setFareLevels] = useState(SUGGESTED_LEVELS_BP);
  const [servicePreset, setServicePreset] = useState<ServicePreset>(market.defaultServicePreset);

  const command: Command | null =
    assignments.length === 0
      ? null
      : {
          type: 'open_route',
          airline: overview.airline,
          stops: market.stops,
          assignments,
          fare_levels_bp: fareLevels,
          service_preset: servicePreset,
        };
  const estimate = useEstimate(useDebouncedValue(command));
  const label = market.stopCodes.join('–');

  const handleSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!command) {
      return;
    }
    submit.mutate(command, {
      onSuccess: () => {
        showNotice(t('open.queued', { route: label }));
        onOpened();
      },
    });
  };

  return (
    <form className="form" onSubmit={handleSubmit}>
      <h3>{t('open.title')}</h3>
      <div className="field">
        <span>{t('open.aircraft')}</span>
        <AssignmentEditor options={market.configs} value={assignments} onChange={setAssignments} />
      </div>
      <label className="field">
        <span>{t('open.service', { class: t(`common:routeClass.${market.routeClass}`) })}</span>
        <select
          value={servicePreset}
          onChange={(event) => setServicePreset(event.target.value as ServicePreset)}
        >
          {SERVICE_PRESETS.map((preset) => (
            <option key={preset} value={preset}>
              {t(`common:servicePreset.${preset}`)}
            </option>
          ))}
        </select>
      </label>
      <FareLevelsEditor
        value={fareLevels}
        offered={offeredClasses(assignments, market.configs)}
        min={market.minFareLevelBp}
        max={market.maxFareLevelBp}
        onChange={setFareLevels}
      />
      {command &&
        (estimate.isError ? (
          <p className="error">{errorMessage(estimate.error)}</p>
        ) : (
          <EstimateTable estimate={estimate.data} isUpdating={estimate.isFetching} />
        ))}
      {submit.isError && <p className="error">{errorMessage(submit.error)}</p>}
      <button
        type="submit"
        className="primary"
        disabled={!command || submit.isPending || estimate.isError}
      >
        {t('open.submit')}
      </button>
      <p className="hint">{t('open.hint')}</p>
    </form>
  );
}
