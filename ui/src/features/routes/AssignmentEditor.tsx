import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { ConfigOption } from '../../bindings/ConfigOption';
import type { RouteAssignment } from '../../bindings/RouteAssignment';
import { formatDuration } from '../../utils/format';
import { configLabel } from '../fleet/configLabel';
import { defaultAssignment } from './assignments';

/** Most weekly round trips one configuration can be given on a route. */
const MAX_WEEKLY_ROUND_TRIPS = 70;

/** Props of {@link AssignmentEditor}. */
export type AssignmentEditorProps = {
  /**
   * Configurations the core offers for the route: in the fleet, with the
   * range for its longest leg, plus those already flying it.
   */
  options: ConfigOption[];
  /** The configurations flying the route and their weekly round trips. */
  value: RouteAssignment[];
  /** Called with the changed list. */
  onChange: (value: RouteAssignment[]) => void;
};

/**
 * Picks the aircraft configurations that fly a route and how often each
 * does. A type with two cabin layouts is two configurations. Only the
 * configurations the core lists as valid can be added.
 */
export function AssignmentEditor({ options, value, onChange }: AssignmentEditorProps) {
  const { t } = useTranslation('routes');
  const keyOf = (config: RouteAssignment['config']) => JSON.stringify(config);
  const optionOf = (config: RouteAssignment['config']) =>
    options.find((o) => keyOf(o.config.config) === keyOf(config));
  const unused = options.filter(
    (o) => !value.some((a) => keyOf(a.config) === keyOf(o.config.config)),
  );
  const [adding, setAdding] = useState(0);
  const toAdd = unused[Math.min(adding, unused.length - 1)];

  const setTrips = (index: number, trips: number) =>
    onChange(
      value.map((a, i) =>
        i === index
          ? { ...a, weeklyRoundTrips: Math.min(MAX_WEEKLY_ROUND_TRIPS, Math.max(1, trips || 1)) }
          : a,
      ),
    );

  return (
    <div className="assignment-editor">
      {value.length === 0 && <p className="hint">{t('assignments.empty')}</p>}
      {value.map((assignment, index) => {
        const option = optionOf(assignment.config);
        return (
          <div key={keyOf(assignment.config)} className="assignment-row">
            <div>
              <strong>{option ? configLabel(option.config, t) : '?'}</strong>
              {option && (
                <div className="hint">
                  {t('assignments.fit', {
                    available: option.available,
                    trips: option.roundTripsPerAircraftPerWeek,
                    block: option.blockMinutes.map(formatDuration).join(' + '),
                  })}
                </div>
              )}
            </div>
            <label className="inline-field">
              {t('assignments.trips')}
              <input
                type="number"
                min={1}
                max={MAX_WEEKLY_ROUND_TRIPS}
                value={assignment.weeklyRoundTrips}
                onChange={(event) => setTrips(index, Number(event.target.value))}
              />
            </label>
            <button
              type="button"
              className="icon-button"
              aria-label={t('assignments.remove')}
              onClick={() => onChange(value.filter((_, i) => i !== index))}
            >
              ×
            </button>
          </div>
        );
      })}
      {toAdd ? (
        <div className="button-row">
          <select
            aria-label={t('assignments.pick')}
            value={Math.min(adding, unused.length - 1)}
            onChange={(event) => setAdding(Number(event.target.value))}
          >
            {unused.map((option, i) => (
              <option key={keyOf(option.config.config)} value={i}>
                {t('assignments.option', {
                  config: configLabel(option.config, t),
                  available: option.available,
                })}
              </option>
            ))}
          </select>
          <button
            type="button"
            onClick={() => {
              onChange([...value, defaultAssignment(toAdd)]);
              setAdding(0);
            }}
          >
            {t('assignments.add')}
          </button>
        </div>
      ) : (
        options.length === 0 && <p className="hint">{t('assignments.noOptions')}</p>
      )}
    </div>
  );
}
