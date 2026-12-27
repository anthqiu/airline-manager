import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { AircraftCatalog } from '../../bindings/AircraftCatalog';
import type { AircraftTypeId } from '../../bindings/AircraftTypeId';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { HelpButton } from '../../components/HelpButton';
import { ErrorNote } from '../../components/ErrorNote';
import { Dialog } from '../../components/Dialog';
import { useCatalog } from '../../hooks/gameQueries';
import { formatArrival } from '../../utils/formatArrival';
import { ACQUIRE_MODES, type AcquireMode } from './acquireMode';
import type { AircraftOffer } from './aircraftOffer';
import { AircraftOrderPage } from './AircraftOrderPage';
import { NewMarket } from './NewMarket';
import type { CabinDraft } from './useCabinDraft';
import { UsedMarket } from './UsedMarket';

/** Props of {@link AcquireAircraftDialog}. */
export type AcquireAircraftDialogProps = {
  /** The company overview. */
  overview: CompanyOverview;
  /** Closes the dialog. */
  onClose: () => void;
};

/**
 * Gets aircraft, on two subpages with the same layout: the types that can be
 * ordered new, and the used market. Both have filters on the left and the
 * matches on the right; picking one opens its page to buy or lease it.
 */
export function AcquireAircraftDialog({ overview, onClose }: AcquireAircraftDialogProps) {
  const { t } = useTranslation('fleet');
  const catalog = useCatalog();
  const [mode, setMode] = useState<AcquireMode>('new');
  const [opened, setOpened] = useState<AircraftOffer | null>(null);
  // The cabin last ordered for each type, so more of the same take two clicks.
  const [cabins, setCabins] = useState<Partial<Record<AircraftTypeId, CabinDraft>>>({});
  const Market = mode === 'new' ? NewMarket : UsedMarket;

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
                  setOpened(null);
                }}
              >
                {t(`mode.${option}`)}
              </button>
            ))}
          </div>
          <p className="hint">
            {modeTerms(mode, catalog.data, t)} <HelpButton topic="acquiring" />
          </p>
          {opened && (
            <AircraftOrderPage
              offer={opened}
              terms={catalog.data.terms}
              airline={overview.airline}
              initialCabin={cabins[opened.type.id]}
              onBack={() => setOpened(null)}
              onOrdered={(cabin) => {
                setCabins({ ...cabins, [opened.type.id]: cabin });
                // A used aircraft is gone now; of a new type the player can order more.
                if (opened.listing) {
                  setOpened(null);
                }
              }}
            />
          )}
          {/* Hidden rather than removed, so going back finds the same search. */}
          <div style={{ display: opened ? 'none' : 'contents' }}>
            <Market
              catalog={catalog.data}
              manufacturers={manufacturersOf(catalog.data)}
              onOpen={setOpened}
            />
          </div>
        </>
      )}
    </Dialog>
  );
}

/** The terms line of a subpage. */
function modeTerms(
  mode: AcquireMode,
  { terms }: AircraftCatalog,
  t: ReturnType<typeof useTranslation>['t'],
): string {
  return mode === 'new'
    ? t('terms.new', {
        arrival: formatArrival(terms.newDeliveryTurns, t),
        minTerm: terms.dryLeaseMinTermTurns,
      })
    : t('terms.used', {
        buyArrival: formatArrival(terms.usedDeliveryTurns, t),
        leaseArrival: formatArrival(terms.usedLeaseDeliveryTurns, t),
      });
}

/** Every manufacturer in the catalog, alphabetically. */
function manufacturersOf(catalog: AircraftCatalog): string[] {
  return [...new Set(catalog.aircraftTypes.map((type) => type.manufacturer))].sort((a, b) =>
    a.localeCompare(b),
  );
}
