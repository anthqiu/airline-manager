import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from '@tauri-apps/plugin-notification';

/**
 * Shows a system notification, but only while the window is in the
 * background: a player looking at the game needs no banner.
 *
 * @param title - First line of the notification.
 * @param body - Second line.
 *
 * @remarks
 * Asks for permission the first time. Failures are ignored: a missing
 * notification must never break the game.
 */
export async function notifyInBackground(title: string, body: string): Promise<void> {
  if (document.hasFocus()) {
    return;
  }
  try {
    const isGranted = (await isPermissionGranted()) || (await requestPermission()) === 'granted';
    if (isGranted) {
      sendNotification({ title, body });
    }
  } catch {
    // Notifications are optional.
  }
}
