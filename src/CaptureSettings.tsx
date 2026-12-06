import { useEffect, useState } from 'react';
import type { ClipboardHistory, PrivacySettings } from './clipboard';

export function CaptureSettings({ history, onError, onClear }: {
  history: ClipboardHistory;
  onError(message: string): void;
  onClear(): void;
}) {
  const [draft, setDraft] = useState<PrivacySettings>();
  const [excluded, setExcluded] = useState('');
  const [saved, setSaved] = useState(false);
  const load = history.preferences;
  useEffect(() => {
    if (!load) return;
    let active = true;
    void load().then((next) => {
      if (active) {
        setDraft(next);
        setExcluded(next.excludedApps.join('\n'));
      }
    }).catch(() => { if (active) onError('Could not load privacy preferences.'); });
    return () => { active = false; };
  }, [load, onError]);

  if (!draft) return null;
  const number = (key: 'retentionCount' | 'retentionDays' | 'retentionMb', value: number) => {
    setDraft({ ...draft, [key]: value });
    setSaved(false);
  };

  return (
    <>
      <form className="privacy-settings" onSubmit={(event) => {
        event.preventDefault();
        const data = { ...draft, excludedApps: excluded.split('\n').map((name) => name.trim()).filter(Boolean) };
        void history.savePreferences?.(data).then(() => setSaved(true)).catch((reason: unknown) => {
          onError(typeof reason === 'string' ? reason : 'Could not save privacy preferences.');
        });
      }}>
        <fieldset>
          <legend>Retention</legend>
          <label className="setting-row">Maximum unpinned items <input type="number" min="1" max="5000" value={draft.retentionCount} onChange={(event) => number('retentionCount', event.target.valueAsNumber || 0)} /></label>
          <label className="setting-row">Unpinned history age (days) <input type="number" min="1" max="365" value={draft.retentionDays} onChange={(event) => number('retentionDays', event.target.valueAsNumber || 0)} /></label>
          <label className="setting-row">Storage target (MiB) <input type="number" min="16" max="256" value={draft.retentionMb} onChange={(event) => number('retentionMb', event.target.valueAsNumber || 0)} /></label>
        </fieldset>
        <label className="excluded-label">Excluded apps (one executable name per line)
          <textarea rows={3} value={excluded} maxLength={12800} onChange={(event) => { setExcluded(event.target.value); setSaved(false); }} />
        </label>
        <label className="setting-row">Show capture notices <input type="checkbox" checked={draft.notifications}
          onChange={(event) => { setDraft({ ...draft, notifications: event.target.checked }); setSaved(false); }} /></label>
        <button type="submit" className="setting-row">Save capture settings</button>
        {saved && <span role="status">Capture settings saved.</span>}
      </form>
      <button className="setting-row danger" onClick={onClear}>Clear history…</button>
    </>
  );
}
