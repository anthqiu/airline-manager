import { useEffect } from 'react';
import { useTranslation } from 'react-i18next';
import { useOverview } from '../../hooks/gameQueries';
import { registerAppActions } from '../../services/appActions';
import { errorMessage } from '../../services/errorMessage';
import { SCREEN_ORDER, withShortcut } from '../../services/shortcuts';
import { useShellStore } from '../../stores/shellStore';
import { useUiStore } from '../../stores/uiStore';
import { FinanceScreen } from '../finance/FinanceScreen';
import { FleetScreen } from '../fleet/FleetScreen';
import { ReportScreen } from '../report/ReportScreen';
import { MapScreen } from '../route-map/MapScreen';
import { RoutesScreen } from '../routes/RoutesScreen';
import { ScheduleScreen } from '../schedule/ScheduleScreen';
import { TopBar } from './TopBar';
import { TurnProgressOverlay } from './TurnProgressOverlay';

/** How long a notice stays on screen. Unit: milliseconds. */
const NOTICE_MS = 6000;

/**
 * The in-game layout: top bar, screen navigation and the active screen.
 * `CmdOrCtrl+1` to `CmdOrCtrl+6` switch screens.
 */
export function GameShell() {
  const { t } = useTranslation('game');
  const overview = useOverview();
  const screen = useUiStore((s) => s.screen);
  const setScreen = useUiStore((s) => s.setScreen);
  const turnProgress = useUiStore((s) => s.turnProgress);
  const platform = useShellStore((s) => s.shell.platform);

  useEffect(
    () =>
      registerAppActions(
        Object.fromEntries(
          SCREEN_ORDER.map((option) => [`screen:${option}`, () => setScreen(option)]),
        ),
      ),
    [setScreen],
  );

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
        {SCREEN_ORDER.map((option) => (
          <button
            key={option}
            type="button"
            title={withShortcut(t(`nav.${option}`), `screen:${option}`, platform)}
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
        {screen === 'report' && <ReportScreen />}
        {screen === 'finance' && <FinanceScreen overview={overview.data} />}
      </main>
      {turnProgress && <TurnProgressOverlay progress={turnProgress} />}
      <NoticeToast />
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
