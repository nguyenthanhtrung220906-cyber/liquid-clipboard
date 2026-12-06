import { useEffect, useState } from 'react';

export interface WindowStatus {
  topmost: boolean;
  glass: boolean;
  hotkeyUnavailable: boolean;
}

export type WindowAction = 'hide' | 'minimize' | 'maximize' | 'topmost' | 'solid' | 'reset';

export interface NativeWindow {
  status(): Promise<WindowStatus>;
  action(action: WindowAction): Promise<void>;
  subscribe(onStatus: (status: WindowStatus) => void, openSettings: () => void,
    onError: (message: string) => void): () => void;
}

export function App({ nativeWindow }: { nativeWindow?: NativeWindow } = {}) {
  const [status, setStatus] = useState<WindowStatus>({
    topmost: true, glass: false, hotkeyUnavailable: false,
  });
  const [settings, setSettings] = useState(false);
  const [error, setError] = useState('');

  useEffect(() => {
    if (!nativeWindow) return;
    let active = true;
    const onError = (message: string) => { if (active) setError(message); };
    const dispose = nativeWindow.subscribe(
      (next) => { if (active) setStatus(next); },
      () => { if (active) setSettings(true); },
      onError,
    );
    void nativeWindow.status().then((next) => {
      if (active) setStatus(next);
    }).catch(() => onError('Could not read window preferences.'));
    return () => {
      active = false;
      dispose();
    };
  }, [nativeWindow]);

  function act(action: WindowAction) {
    setError('');
    void nativeWindow?.action(action).catch((reason: unknown) => {
      setError(typeof reason === 'string' ? reason : 'The window action failed.');
    });
  }

  return (
    <main className={status.glass ? 'shell glass' : 'shell solid'}>
      <header className="titlebar">
        <h1 data-tauri-drag-region>Liquid Clipboard</h1>
        <button type="button" aria-expanded={settings} onClick={() => setSettings(!settings)}>
          Settings
        </button>
        <button type="button" aria-label="Always on top" aria-pressed={status.topmost}
          onClick={() => act('topmost')}>Top</button>
        <button type="button" aria-label="Minimize" onClick={() => act('minimize')}>−</button>
        <button type="button" aria-label="Maximize or restore" onClick={() => act('maximize')}>□</button>
        <button type="button" aria-label="Hide to tray" onClick={() => act('hide')}>×</button>
      </header>
      {status.hotkeyUnavailable && (
        <p role="status" className="notice">Alt+V is already in use or unavailable. Open Liquid Clipboard from its tray icon.</p>
      )}
      {error && <p role="alert" className="notice">{error}</p>}
      {settings && (
        <section aria-label="Window settings" className="settings">
          <button type="button" onClick={() => act('solid')}>
            {status.glass ? 'Use solid background' : 'Use glass background'}
          </button>
          <button type="button" onClick={() => act('reset')}>Reset window position and size</button>
        </section>
      )}
    </main>
  );
}
