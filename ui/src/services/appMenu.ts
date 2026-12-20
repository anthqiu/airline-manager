import { Menu, MenuItem, PredefinedMenuItem, Submenu } from '@tauri-apps/api/menu';
import i18n from '../i18n';
import { runAppAction } from './appActions';
import { acceleratorsFor, type AppAction, SCREEN_ORDER } from './shortcuts';
import { isTextEditable } from './webviewGuards';

/** Menu items that only work while a game is running. */
const inGameItems: MenuItem[] = [];

/**
 * Builds the macOS menu bar from the UI's translations and installs it.
 *
 * @remarks
 * macOS apps must have a menu bar: without the Edit menu, copy and paste do
 * not even work in text fields. Windows and Linux games normally have none,
 * so this is only called on macOS (see `main.tsx`).
 *
 * Undo and Redo are custom items: in a text field they undo typing, as the
 * standard items would; elsewhere they undo the queued game changes.
 */
export async function installAppMenu(): Promise<void> {
  const t = i18n.getFixedT(null, 'menu');
  const separator = () => PredefinedMenuItem.new({ item: 'Separator' });
  // Game items start disabled: the app opens on the start screen.
  const action = async (id: AppAction, text: string) => {
    const item = await MenuItem.new({
      id,
      text,
      accelerator: acceleratorsFor(id, 'macos')[0],
      enabled: false,
      action: () => runAppAction(id),
    });
    inGameItems.push(item);
    return item;
  };
  const editAction = async (id: 'undo' | 'redo', text: string) =>
    MenuItem.new({
      id,
      text,
      accelerator: acceleratorsFor(id, 'macos')[0],
      action: () => {
        if (isTextEditable(document.activeElement)) {
          // execCommand is deprecated but still the only way to reach the
          // text field's own undo stack from script.
          document.execCommand(id);
        } else {
          runAppAction(id);
        }
      },
    });

  const appName = t('appName');
  const appMenu = await Submenu.new({
    text: appName,
    items: [
      await PredefinedMenuItem.new({
        item: { About: { name: appName } },
        text: t('about', { appName }),
      }),
      await separator(),
      await PredefinedMenuItem.new({ item: 'Services', text: t('services') }),
      await separator(),
      await PredefinedMenuItem.new({ item: 'Hide', text: t('hide', { appName }) }),
      await PredefinedMenuItem.new({ item: 'HideOthers', text: t('hideOthers') }),
      await PredefinedMenuItem.new({ item: 'ShowAll', text: t('showAll') }),
      await separator(),
      await PredefinedMenuItem.new({ item: 'Quit', text: t('quit', { appName }) }),
    ],
  });
  const gameMenu = await Submenu.new({
    text: t('game'),
    items: [
      await action('save', t('save')),
      await separator(),
      await action('endTurn', t('endTurn')),
    ],
  });
  const editMenu = await Submenu.new({
    text: t('edit'),
    items: [
      await editAction('undo', t('undo')),
      await editAction('redo', t('redo')),
      await separator(),
      await PredefinedMenuItem.new({ item: 'Cut', text: t('cut') }),
      await PredefinedMenuItem.new({ item: 'Copy', text: t('copy') }),
      await PredefinedMenuItem.new({ item: 'Paste', text: t('paste') }),
      await PredefinedMenuItem.new({ item: 'SelectAll', text: t('selectAll') }),
    ],
  });
  const screenItems: MenuItem[] = [];
  for (const screen of SCREEN_ORDER) {
    screenItems.push(await action(`screen:${screen}`, i18n.t(`game:nav.${screen}`)));
  }
  const viewMenu = await Submenu.new({
    text: t('view'),
    items: [
      ...screenItems,
      await separator(),
      await PredefinedMenuItem.new({ item: 'Fullscreen', text: t('fullscreen') }),
    ],
  });
  const windowMenu = await Submenu.new({
    text: t('window'),
    items: [
      await PredefinedMenuItem.new({ item: 'Minimize', text: t('minimize') }),
      await PredefinedMenuItem.new({ item: 'Zoom', text: t('zoom') }),
      await separator(),
      await PredefinedMenuItem.new({ item: 'CloseWindow', text: t('closeWindow') }),
    ],
  });
  const menu = await Menu.new({ items: [appMenu, gameMenu, editMenu, viewMenu, windowMenu] });
  await menu.setAsAppMenu();
  await windowMenu.setAsWindowsMenuForNSApp();
}

/**
 * Enables the game menu items while a game runs and disables them on the
 * start screen. Does nothing where no native menu was built.
 */
export async function setAppMenuInGame(isInGame: boolean): Promise<void> {
  await Promise.all(inGameItems.map((item) => item.setEnabled(isInGame)));
}
