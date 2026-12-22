import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { useOverview } from '../../hooks/gameQueries';
import { errorMessage } from '../../services/errorMessage';
import { type GameScreen, useUiStore } from '../../stores/uiStore';
import { CompetitorsScreen } from '../competitors/CompetitorsScreen';
import { FinanceScreen } from '../finance/FinanceScreen';
import { EconomyScreen } from '../economy/EconomyScreen';
import { FleetScreen } from '../fleet/FleetScreen';
import { ReportScreen } from '../report/ReportScreen';
import { PropertyScreen } from '../property/PropertyScreen';
import { MapScreen } from '../route-map/MapScreen';
import { RoutesScreen } from '../routes/RoutesScreen';
import { HubsScreen } from '../hubs/HubsScreen';
import { ScheduleScreen } from '../schedule/ScheduleScreen';
import { ServiceScreen } from '../service/ServiceScreen';
import { SlotsScreen } from '../slots/SlotsScreen';
import { QuickTour } from '../tour/QuickTour';
import { VpScreen } from '../vps/VpScreen';
import { TopBar } from './TopBar';
import { TurnProgressOverlay } from './TurnProgressOverlay';

/** Screens in navigation order. */
const SCREENS: GameScreen[] = [
  'map',
  'routes',
  'fleet',
  'schedule',
  'hubs',
  'slots',
  'service',
  'vps',
  'property',
  'competitors',
  'report',
  'economy',
  'finance',
];

/** How long a notice stays on screen. Unit: milliseconds. */
const NOTICE_MS = 6000;

/**
 * The in-game layout: top bar, screen navigation and the active screen.
 */
export function GameShell() {
  const { t } = useTranslation('game');
  const overview = useOverview();
  const screen = useUiStore((s) => s.screen);
  const setScreen = useUiStore((s) => s.setScreen);
  const turnProgress = useUiStore((s) => s.turnProgress);

  if (overview.isPending) {
    return <div className="status">{t('common:loading')}</div>;
  }
  if (overview.isError) {
    return <div className="status">{errorMessage(overview.error)}</div>;
  }
  return (
    <div className="game-shell">
      <TopBar overview={overview.data} />
      <nav className="screen-nav" aria-label={t('nav.label')}>
        {SCREENS.map((option) => (
          <button
            key={option}
            type="button"
            data-tour={`nav-${option}`}
            aria-current={screen === option ? 'page' : undefined}
            onClick={() => setScreen(option)}
          >
            {t(`nav.${option}`)}
          </button>
        ))}
      </nav>
      <main className="screen">
        {screen === 'map' && <MapScreen overview={overview.data} />}
        {screen === 'routes' && <RoutesScreen />}
        {screen === 'fleet' && <FleetScreen overview={overview.data} />}
        {screen === 'schedule' && <ScheduleScreen />}
        {screen === 'hubs' && <HubsScreen />}
        {screen === 'service' && <ServiceScreen />}
        {screen === 'vps' && <VpScreen />}
        {screen === 'property' && <PropertyScreen />}
        {screen === 'slots' && <SlotsScreen />}
        {screen === 'competitors' && <CompetitorsScreen />}
        {screen === 'report' && <ReportScreen />}
        {screen === 'economy' && <EconomyScreen />}
        {screen === 'finance' && <FinanceScreen overview={overview.data} />}
      </main>
      {turnProgress && <TurnProgressOverlay progress={turnProgress} />}
      <NoticeToast />
      <QuickTour overview={overview.data} />
    </div>
  );
}

/** Shows the UI store's notice for a few seconds. */
function NoticeToast() {
  const notice = useUiStore((s) => s.notice);
  const dismiss = useUiStore((s) => s.dismissNotice);
  useEffect(() => {
    if (!notice) {
      return;
    }
    const timer = window.setTimeout(dismiss, NOTICE_MS);
    return () => window.clearTimeout(timer);
  }, [notice, dismiss]);
  if (!notice) {
    return null;
  }
  return (
    <div className="toast" role="status" onClick={dismiss}>
      {notice}
    </div>
  );
}
