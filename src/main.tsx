import { invoke, isTauri } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { createRoot } from 'react-dom/client';
import { App, type NativeWindow, type WindowStatus } from './App';
import './window.css';

const nativeWindow: NativeWindow = {
  status: () => invoke<WindowStatus>('window_status'),
  action: (action) => invoke('window_action', { action }),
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

const root = document.getElementById('root');
if (!root) throw new Error('Application root is missing');
createRoot(root).render(<App nativeWindow={isTauri() ? nativeWindow : undefined} />);
