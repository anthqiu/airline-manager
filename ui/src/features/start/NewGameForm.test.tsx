// @vitest-environment jsdom
import { QueryClientProvider } from '@tanstack/react-query';
import { cleanup, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { createQueryClient } from '../../App';
import i18n from '../../i18n';
import { coreApi } from '../../services/coreApi';
import { useUiStore } from '../../stores/uiStore';
import { NewGameForm } from './NewGameForm';

vi.mock('../../services/coreApi', () => ({
  coreApi: {
    listScenarios: vi.fn(async () => [
      {
        key: 'sandbox_start',
        name: 'Sandbox',
        description: 'Free start',
        customStart: true,
        defaultHomeBase: 1,
        defaultAirlineName: 'Horizon Air Lines',
        defaultAiAirlines: 6,
        maxAiAirlines: 20,
      },
      {
        key: 'us_east_hubs',
        name: 'US East',
        description: 'Fixed start',
        customStart: false,
        defaultHomeBase: 0,
        defaultAirlineName: 'Aurora',
        defaultAiAirlines: 0,
        maxAiAirlines: 20,
      },
    ]),
    listAirports: vi.fn(async () => [
      airport(0, 'LHR', 'Heathrow', 'London', 9000),
      airport(1, 'AMS', 'Schiphol', 'Amsterdam', 1500),
    ]),
    newGame: vi.fn(async () => ({})),
  },
}));

function airport(id: number, iataCode: string, name: string, cityName: string, population: number) {
  return {
    id,
    iataCode,
    name,
    municipality: cityName,
    isoCountry: 'XX',
    lonDeg: 0,
    latDeg: 0,
    city: id,
    cityName,
    cityPopulationThousands: population,
  };
}

function renderForm() {
  return render(
    <QueryClientProvider client={createQueryClient()}>
      <NewGameForm />
    </QueryClientProvider>,
  );
}

describe('NewGameForm', () => {
  beforeAll(async () => {
    await i18n.changeLanguage('en');
  });
  afterEach(cleanup);

  it('starts a sandbox game with the chosen name and home base', async () => {
    renderForm();
    const name = await screen.findByDisplayValue('Horizon Air Lines');
    fireEvent.change(name, { target: { value: 'Test Air' } });
    fireEvent.change(screen.getByRole('searchbox'), { target: { value: 'london' } });
    fireEvent.click(await screen.findByRole('option', { name: /LHR/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Start game' }));

    await waitFor(() => expect(useUiStore.getState().isInGame).toBe(true));
    expect(coreApi.newGame).toHaveBeenCalledWith('sandbox_start', {
      airlineName: 'Test Air',
      homeBase: 0,
      aiAirlines: 6,
      randomEvents: 'normal',
    });
  });

  it('sends no choices for a fixed scenario', async () => {
    renderForm();
    fireEvent.click(await screen.findByRole('radio', { name: /US East/ }));
    expect(screen.queryByRole('searchbox')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Start game' }));
    await waitFor(() =>
      expect(coreApi.newGame).toHaveBeenLastCalledWith('us_east_hubs', {
        airlineName: null,
        homeBase: null,
        aiAirlines: 0,
        randomEvents: 'normal',
      }),
    );
  });
});
