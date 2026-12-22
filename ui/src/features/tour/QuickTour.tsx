import { useTranslation } from 'react-i18next';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { useUiStore } from '../../stores/uiStore';
import { useManualText } from '../manual/useManualText';
import { TOUR_STEPS, type TourStep } from './tourSteps';
import { useElementRect } from './useElementRect';

/** Gap between an outlined element and its outline. Unit: CSS pixels. */
const OUTLINE_GAP = 3;

/** Props of {@link QuickTour}. */
export type QuickTourProps = {
  /** The company overview; the last card depends on whether there are aircraft yet. */
  overview: CompanyOverview;
};

/**
 * The quick tour: a small card that walks through the screens, one per
 * system, and outlines what it talks about. It never blocks the game, so the
 * player can try things while it is open.
 */
export function QuickTour({ overview }: QuickTourProps) {
  const index = useUiStore((s) => s.tourStep);
  const step = index === null ? undefined : TOUR_STEPS[index];
  if (index === null || !step) {
    return null;
  }
  const hasAircraft = overview.activeAircraft + overview.aircraftOnOrder > 0;
  return <TourCard step={step} index={index} hasAircraft={hasAircraft} />;
}

/** Props of {@link TourCard}. */
type TourCardProps = {
  /** The step shown. */
  step: TourStep;
  /** Its position, from 0. */
  index: number;
  /** Whether the airline has or awaits an aircraft. */
  hasAircraft: boolean;
};

/** One step of the tour. */
function TourCard({ step, index, hasAircraft }: TourCardProps) {
  const { t } = useTranslation('tour');
  const { values } = useManualText();
  const goToStep = useUiStore((s) => s.goToTourStep);
  const endTour = useUiStore((s) => s.endTour);
  const openManual = useUiStore((s) => s.openManual);
  const rect = useElementRect(step.target ?? `nav-${step.screen}`);
  const isLast = index === TOUR_STEPS.length - 1;
  const textKey = isLast && !hasAircraft ? 'textNewAirline' : 'text';
  return (
    <>
      {rect && (
        <div
          className="tour-outline"
          style={{
            left: rect.left - OUTLINE_GAP,
            top: rect.top - OUTLINE_GAP,
            width: rect.width + 2 * OUTLINE_GAP,
            height: rect.height + 2 * OUTLINE_GAP,
          }}
        />
      )}
      <section className="tour-card" aria-label={t('title')} aria-live="polite">
        <header className="dialog-header">
          <h2>{t(`steps.${step.id}.title`)}</h2>
          <span className="hint">
            {t('progress', { number: index + 1, count: TOUR_STEPS.length })}
          </span>
        </header>
        <p>{t(`steps.${step.id}.${textKey}`, values ?? {})}</p>
        <footer className="button-row">
          <button type="button" className="link-button" onClick={() => openManual(step.topic)}>
            {t('readMore')}
          </button>
          <span className="tour-spacer" />
          {!isLast && (
            <button type="button" onClick={endTour}>
              {t('skip')}
            </button>
          )}
          <button type="button" disabled={index === 0} onClick={() => goToStep(index - 1)}>
            {t('back')}
          </button>
          <button
            type="button"
            className="primary"
            onClick={() => (isLast ? endTour() : goToStep(index + 1))}
          >
            {isLast ? t('finish') : t('next')}
          </button>
        </footer>
      </section>
    </>
  );
}
