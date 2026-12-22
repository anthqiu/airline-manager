import { useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftCatalog } from '../../bindings/AircraftCatalog';
import type { AircraftTypeInfo } from '../../bindings/AircraftTypeInfo';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { Dialog } from '../../components/Dialog';
import { useCatalog } from '../../hooks/gameQueries';
import { useLocale } from '../../hooks/useLocale';
import { formatCount, formatMoney } from '../../utils/format';
import { ACQUIRE_MODES, type AcquireMode, isOffered } from './acquireMode';
import { OrderPanel } from './OrderPanel';

/** Props of {@link AcquireAircraftDialog}. */
export type AcquireAircraftDialogProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** Closes the dialog. */
  onClose: () => void;
};

/**
 * Gets aircraft, on three subpages: new aircraft to buy (types in
 * production), used aircraft to buy, and aircraft to lease. Each lists only
 * what matters for that choice; picking a type opens its order with the
 * cabin editor.
 */
export function AcquireAircraftDialog({ overview, onClose }: AcquireAircraftDialogProps) {
  const { t } = useTranslation('fleet');
  const catalog = useCatalog();
  const [mode, setMode] = useState<AcquireMode>('new');
  const [selected, setSelected] = useState<AircraftTypeInfo | null>(null);
  // Empty means every manufacturer.
  const [manufacturer, setManufacturer] = useState('');

  return (
    <Dialog title={t('acquire')} onClose={onClose} isWide isTall>
      {catalog.isError && <ErrorNote error={catalog.error} />}
      {catalog.data && (
        <>
          <div className="segmented" role="tablist" aria-label={t('mode.label')}>
            {ACQUIRE_MODES.map((option) => (
              <button
                key={option}
                type="button"
                role="tab"
                aria-selected={mode === option}
                aria-pressed={mode === option}
                onClick={() => {
                  setMode(option);
                  setSelected(null);
                }}
              >
                {t(`mode.${option}`)}
              </button>
            ))}
          </div>
          <p className="hint">
            {modeTerms(mode, catalog.data, t)} <HelpButton topic="acquiring" />
          </p>
          <label className="inline-field">
            {t('manufacturer.label')}
            <select
              value={manufacturer}
              onChange={(event) => {
                setManufacturer(event.target.value);
                setSelected(null);
              }}
            >
              <option value="">{t('manufacturer.all')}</option>
              {manufacturersOf(catalog.data).map((name) => (
                <option key={name} value={name}>
                  {name}
                </option>
              ))}
            </select>
          </label>
          <div className="acquire-layout">
            <TypeList
              mode={mode}
              manufacturer={manufacturer}
              catalog={catalog.data}
              selected={selected?.id ?? null}
              onSelect={setSelected}
            />
            {selected ? (
              <OrderPanel
                key={`${mode}-${selected.id}`}
                mode={mode}
                type={selected}
                terms={catalog.data.terms}
                airline={overview.airline}
              />
            ) : (
              <p className="hint">{t('pickType')}</p>
            )}
          </div>
        </>
      )}
    </Dialog>
  );
}

/** The terms line of a subpage. */
function modeTerms(
  mode: AcquireMode,
  catalog: AircraftCatalog,
  t: (key: string, values: Record<string, number>) => string,
): string {
  const terms = catalog.terms;
  switch (mode) {
    case 'new':
      return t('terms.new', { count: terms.purchaseDeliveryTurns });
    case 'used':
      return t('terms.used', { count: terms.usedDeliveryTurns });
    case 'lease':
      return t('terms.lease', {
        count: terms.dryLeaseDeliveryTurns,
        minTerm: terms.dryLeaseMinTermTurns,
      });
  }
}

/** Every manufacturer in the catalog, alphabetically. */
function manufacturersOf(catalog: AircraftCatalog): string[] {
  return [...new Set(catalog.aircraftTypes.map((type) => type.manufacturer))].sort((a, b) =>
    a.localeCompare(b),
  );
}

/** Props of {@link TypeList}. */
type TypeListProps = {
  mode: AcquireMode;
  /** Only types of this manufacturer are listed; empty lists all. */
  manufacturer: string;
  catalog: AircraftCatalog;
  selected: number | null;
  onSelect: (type: AircraftTypeInfo) => void;
};

/** The types offered on a subpage, smallest first, with the figures that matter there. */
function TypeList({ mode, manufacturer, catalog, selected, onSelect }: TypeListProps) {
  const { t } = useTranslation('fleet');
  const locale = useLocale();
  const types = useMemo(
    () =>
      catalog.aircraftTypes
        .filter((type) => isOffered(type, mode))
        .filter((type) => manufacturer === '' || type.manufacturer === manufacturer)
        .sort((a, b) => a.seatsMax - b.seatsMax || a.id - b.id),
    [catalog, mode, manufacturer],
  );
  return (
    // The list scrolls on its own; the order panel beside it sets the dialog's height.
    <div className="type-list-scroll">
      <table className="data-table type-list">
        <thead>
          <tr>
            <th>{t('columns.type')}</th>
            <th className="numeric">{t('spec.seats')}</th>
            <th className="numeric">{t('spec.range')}</th>
            {mode === 'new' && <th className="numeric">{t('spec.price')}</th>}
            {mode === 'used' && <th className="numeric">{t('spec.usedPrices')}</th>}
            {mode === 'lease' && <th className="numeric">{t('spec.rent')}</th>}
          </tr>
        </thead>
        <tbody>
          {types.map((type) => {
            const seats = type.presets.map((p) => p.totalSeats);
            const usedPrices = type.usedOffers.map((o) => o.priceCents);
            const rents = [
              ...(type.inProduction ? [type.dryLeaseCentsPerMonth] : []),
              ...type.usedOffers.map((o) => o.dryLeaseCentsPerMonth),
            ];
            return (
              <tr
                key={type.id}
                className={type.id === selected ? 'selected' : ''}
                onClick={() => onSelect(type)}
              >
                <td>
                  <button type="button" className="link-button" onClick={() => onSelect(type)}>
                    {type.typeCode}
                  </button>{' '}
                  <span className="hint">{type.name}</span>
                </td>
                <td className="numeric">
                  {Math.min(...seats)}–{Math.max(...seats)}
                </td>
                <td className="numeric">{formatCount(type.rangeKm, locale)} km</td>
                {mode === 'new' && (
                  <td className="numeric">{formatMoney(type.listPriceCents, locale, true)}</td>
                )}
                {mode === 'used' && <td className="numeric">{moneyRange(usedPrices, locale)}</td>}
                {mode === 'lease' && <td className="numeric">{moneyRange(rents, locale)}</td>}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}

/** "low–high" of some amounts, or one amount. */
function moneyRange(cents: number[], locale: string): string {
  const low = Math.min(...cents);
  const high = Math.max(...cents);
  return low === high
    ? formatMoney(low, locale, true)
    : `${formatMoney(low, locale, true)}–${formatMoney(high, locale, true)}`;
}
