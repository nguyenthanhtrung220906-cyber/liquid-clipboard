import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { NativeWindow, WindowStatus } from './App';

const bridge: NativeWindow = {
  status: () => invoke<WindowStatus>('window_status'),
  action: (action) => invoke('window_action', { action }),
  preference: (key, value) => invoke('window_preference', { key, value }),
  subscribe(onStatus, openSettings, onError) {
    const subscriptions = [
      listen<WindowStatus>('window-status', (event) => onStatus(event.payload)),
      listen('open-window-settings', openSettings),
      listen<string>('window-error', (event) => onError(event.payload)),
    ];
    for (const subscription of subscriptions) {
      void subscription.catch(() => onError('Could not subscribe to window events.'));
    }
    return () => {
      for (const subscription of subscriptions) {
        void subscription.then((unsubscribe) => unsubscribe(), () => {});
      }
    };
  },
};
export const nativeWindow = isTauri() ? bridge : undefined;
