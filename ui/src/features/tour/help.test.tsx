// @vitest-environment jsdom
import { QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from 'vitest';
import { createQueryClient } from '../../App';
import type { CompanyOverview } from '../../bindings/CompanyOverview';
import { Dialog } from '../../components/Dialog';
import { ErrorNote } from '../../components/ErrorNote';
import i18n from '../../i18n';
import { asCommandError } from '../../services/errorMessage';
import { hasSeenTour } from '../../services/tourMemory';
import { useUiStore } from '../../stores/uiStore';
import { Manual } from '../manual/ManualDialog';
import { QuickTour } from './QuickTour';
import { TOUR_STEPS } from './tourSteps';

vi.mock('../../services/coreApi', () => ({
  coreApi: { getManualFacts: vi.fn(async () => ({ bankruptcyTurns: 3 })) },
}));

const NEW_AIRLINE = { activeAircraft: 0, aircraftOnOrder: 0 } as CompanyOverview;

function renderHelp(children?: React.ReactNode) {
  return render(
    <QueryClientProvider client={createQueryClient()}>
      {children}
      <QuickTour overview={NEW_AIRLINE} />
      <Manual />
    </QueryClientProvider>,
  );
}

beforeAll(async () => {
  await i18n.changeLanguage('en');
});
beforeEach(() => {
  window.localStorage.clear();
  useUiStore.getState().enterGame();
  useUiStore.getState().closeManual();
});
afterEach(cleanup);

describe('help buttons and the manual', () => {
  it('opens troubleshooting from an error, over the dialog that shows it', async () => {
    const onClose = vi.fn();
    renderHelp(
      <Dialog title="Plan" onClose={onClose}>
        <ErrorNote
          error={asCommandError({
            kind: 'not_enough_aircraft',
            detail: { route: 1, round_trips: 3 },
          })}
        />
      </Dialog>,
    );
    fireEvent.click(screen.getByRole('button', { name: /^Help/ }));
    expect(useUiStore.getState().manualTopic).toBe('fix_schedule');
    const title = i18n.t('manual:topics.fix_schedule.title');
    expect(await screen.findByRole('heading', { name: title })).toBeTruthy();

    // Escape closes only the manual.
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(useUiStore.getState().manualTopic).toBeNull();
    expect(onClose).not.toHaveBeenCalled();
  });

  it('finds topics by their text and opens the screen a topic is about', async () => {
    useUiStore.getState().openManual('slots');
    renderHelp();
    await screen.findByRole('heading', { name: i18n.t('manual:topics.slots.title') });
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'zzzz' } });
    expect(screen.getByText(/zzzz/)).toBeTruthy();
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'BANKRUPT' } });
    fireEvent.click(
      screen.getAllByRole('button', { name: i18n.t('manual:topics.finance.title') })[0],
    );
    fireEvent.click(
      screen.getByRole('button', {
        name: i18n.t('manual:goToScreen', { screen: i18n.t('game:nav.finance') }),
      }),
    );
    expect(useUiStore.getState()).toMatchObject({ screen: 'finance', manualTopic: null });
  });
});

describe('QuickTour', () => {
  it('walks through every step on its screen and is remembered at the end', async () => {
    renderHelp();
    expect(screen.queryByRole('region')).toBeNull();
    useUiStore.getState().startTour();
    for (const step of TOUR_STEPS) {
      await screen.findByRole('heading', { name: i18n.t(`tour:steps.${step.id}.title`) });
      expect(useUiStore.getState().screen).toBe(step.screen);
      expect(hasSeenTour()).toBe(false);
      const isLast = step === TOUR_STEPS[TOUR_STEPS.length - 1];
      if (isLast) {
        expect(screen.getByText(i18n.t('tour:steps.finish.textNewAirline'))).toBeTruthy();
      }
      fireEvent.click(screen.getByRole('button', { name: isLast ? 'Start playing' : 'Next' }));
    }
    expect(useUiStore.getState().tourStep).toBeNull();
    expect(hasSeenTour()).toBe(true);
  });

  it('can be skipped and opens the manual at the topic of the step', async () => {
    useUiStore.getState().startTour();
    renderHelp();
    fireEvent.click(screen.getByRole('button', { name: 'Read more' }));
    expect(useUiStore.getState().manualTopic).toBe(TOUR_STEPS[0].topic);
    useUiStore.getState().closeManual();
    fireEvent.click(await screen.findByRole('button', { name: 'Skip tour' }));
    expect(useUiStore.getState().tourStep).toBeNull();
    expect(hasSeenTour()).toBe(true);
  });
});
