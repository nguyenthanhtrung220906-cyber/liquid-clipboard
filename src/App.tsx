import { useDeferredValue, useEffect, useLayoutEffect, useRef, useState } from 'react';
import {
  Clipboard, LockKeyhole, Minus, Pin, Search, Settings, Square, X,
} from 'lucide-react';
import { categories, filterHistory, type Category, type ClipboardHistory, type ClipboardItem, type ClipboardKind } from './clipboard';
import { ClipboardCard, HistoryState, ItemPreview, Overlay } from './History';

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

type Theme = 'system' | 'dark' | 'light';

export function App({ nativeWindow, history }: { nativeWindow?: NativeWindow; history?: ClipboardHistory } = {}) {
  const [status, setStatus] = useState<WindowStatus>({ topmost: true, glass: false, hotkeyUnavailable: false });
  const [settings, setSettings] = useState(false);
  const [error, setError] = useState('');
  const [theme, setTheme] = useState<Theme>('system');
  const [query, setQuery] = useState('');
  const term = useDeferredValue(query);
  const [category, setCategory] = useState<Category>('All');
  const [selected, setSelected] = useState<string>();
  const [previewId, setPreview] = useState<string>();
  const [menuId, setMenu] = useState<string>();
  const [deleteItem, setDeleteItem] = useState<ClipboardItem>();
  const [detail, setDetail] = useState<{ id: string; data: Partial<ClipboardItem> }>();
  const [copied, setCopied] = useState<string>();
  const search = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLUListElement>(null);
  const copyTimer = useRef<number>(undefined);
  const items = history?.setQuery ? history.items : filterHistory(history?.items ?? [], category, term);
  const preview = history?.state !== 'private' && history?.items.find((item) => item.id === previewId);
  const menu = history?.state !== 'private' && history?.items.find((item) => item.id === menuId);
  const previewDetail = preview && (detail?.id === preview.id ? { ...preview, ...detail.data } : preview);
  const setNativeQuery = history?.setQuery;
  const loadDetail = history?.detail;

  useEffect(() => {
    if (!setNativeQuery) return;
    const timer = window.setTimeout(() => setNativeQuery(category, query), 120);
    return () => window.clearTimeout(timer);
  }, [category, query, setNativeQuery]);

  useEffect(() => {
    if (!previewId || !loadDetail || history?.state === 'private') return;
    let active = true;
    void loadDetail(previewId).then((data) => {
      if (active) setDetail({ id: previewId, data });
    }).catch(() => { if (active) setError('Could not load full preview.'); });
    return () => { active = false; };
  }, [previewId, loadDetail, history?.state]);

  useEffect(() => {
    if (!nativeWindow) return;
    let active = true;
    const onError = (message: string) => { if (active) setError(message); };
    const dispose = nativeWindow.subscribe(
      (next) => { if (active) setStatus(next); },
      () => { if (active) setSettings(true); },
      onError,
    );
    void nativeWindow.status().then((next) => { if (active) setStatus(next); })
      .catch(() => onError('Could not read window preferences.'));
    return () => { active = false; dispose(); };
  }, [nativeWindow]);
  useEffect(() => () => window.clearTimeout(copyTimer.current), []);
  useLayoutEffect(() => {
    if (settings || menu || deleteItem) return;
    const focusSearch = (event: KeyboardEvent) => {
      if (!event.ctrlKey || event.key.toLowerCase() !== 'f') return;
      event.preventDefault();
      search.current?.focus();
      search.current?.select();
    };
    window.addEventListener('keydown', focusSearch);
    return () => window.removeEventListener('keydown', focusSearch);
  }, [settings, menu, deleteItem]);

  function act(action: WindowAction) {
    setError('');
    void nativeWindow?.action(action).catch((reason: unknown) => {
      setError(typeof reason === 'string' ? reason : 'The window action failed.');
    });
  }

  async function perform(action: 'copy' | 'pin' | 'remove', item: ClipboardItem, plain = false) {
    if (!history || (action === 'copy' && history.canCopy === false)) return;
    setError('');
    try {
      if (action === 'copy') {
        await history.copy(item.id, plain);
        setCopied(item.id);
        window.clearTimeout(copyTimer.current);
        copyTimer.current = window.setTimeout(() => setCopied(undefined), 1500);
      } else {
        await history[action](item.id);
        if (action === 'remove' && previewId === item.id) setPreview(undefined);
      }
    } catch (reason) {
      setError(reason instanceof Error ? reason.message : 'The clipboard action failed.');
    }
  }

  function changePolicy(action: Parameters<NonNullable<ClipboardHistory['policy']>>[0]) {
    setError('');
    if (action === 'private') {
      setPreview(undefined);
      setMenu(undefined);
      setSelected(undefined);
      setQuery('');
      setDetail(undefined);
      setDeleteItem(undefined);
    }
    void history?.policy?.(action).catch((reason: unknown) => {
      setError(typeof reason === 'string' ? reason : 'Could not change capture preferences.');
    });
  }

  function chooseCategory(value: Category) {
    setCategory(value);
    setSelected(undefined);
    list.current?.scrollTo({ top: 0 });
  }

  function focusItem(id: string) {
    for (const button of list.current?.querySelectorAll<HTMLButtonElement>('[data-item-id]') ?? []) {
      if (button.dataset.itemId === id) { button.focus(); break; }
    }
  }

  function closePreview() {
    setPreview(undefined);
    setDetail(undefined);
    if (previewId) focusItem(previewId);
  }

  function keyboard(event: React.KeyboardEvent<HTMLElement>) {
    if (menu || settings || deleteItem) return;
    if (event.key === 'Escape') {
      if (preview) closePreview();
      else if (query) setQuery('');
      else if (event.target !== search.current) act('hide');
      return;
    }
    const onSearch = event.target === search.current;
    if (onSearch && event.key !== 'ArrowDown') return;
    const index = items.findIndex((item) => item.id === selected);
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      if (event.altKey || !items.length) return;
      event.preventDefault();
      const next = event.key === 'ArrowDown' ? (onSearch ? 0 : index + 1) : index - 1;
      focusItem(items[Math.max(0, Math.min(items.length - 1, next))].id);
    } else if (index >= 0 && event.target instanceof HTMLElement && event.target.dataset.itemId) {
      if (event.key === 'Enter') { event.preventDefault(); void perform('copy', items[index]); }
      if (event.key === 'Delete') { event.preventDefault(); setDeleteItem(items[index]); }
      if (event.key === 'ContextMenu' || (event.key === 'F10' && event.shiftKey)) {
        event.preventDefault(); setMenu(items[index].id);
      }
    }
  }

  const control = (label: string, action: WindowAction, icon: React.ReactNode, pressed?: boolean) =>
    <button className="icon-button" aria-label={label} title={label} aria-pressed={pressed}
      disabled={!nativeWindow} onClick={() => act(action)}>{icon}</button>;

  const state = history?.state ?? 'ready';
  return (
    <main className={`shell ${status.glass ? 'glass' : 'solid'}`} data-theme={theme} onKeyDown={keyboard}>
      <header className="titlebar">
        <div className="brand" data-tauri-drag-region>
          <Clipboard size={17} aria-hidden data-tauri-drag-region />
          <h1 data-tauri-drag-region>Liquid Clipboard</h1>
        </div>
        <div className="window-controls">
          <button className="icon-button" aria-label="Settings" title="Settings" aria-expanded={settings}
            onClick={() => setSettings(true)}><Settings size={16} aria-hidden /></button>
          {control('Always on top', 'topmost', <Pin size={16} aria-hidden />, status.topmost)}
          {control('Minimize', 'minimize', <Minus size={16} aria-hidden />)}
          {control('Maximize or restore', 'maximize', <Square size={13} aria-hidden />)}
          {control('Hide to tray', 'hide', <X size={17} aria-hidden />)}
        </div>
      </header>
      <div className="toolbar">
        <div className="search">
          <Search size={17} aria-hidden />
          <input ref={search} type="search" aria-label="Search clipboard history" placeholder="Search clipboard…"
            value={query} onChange={(event) => setQuery(event.target.value)} />
          {query && <button className="icon-button" aria-label="Clear search" onClick={() => { setQuery(''); search.current?.focus(); }}><X size={15} aria-hidden /></button>}
          {!query && <kbd>Ctrl F</kbd>}
        </div>
        <nav className="categories" aria-label="Clipboard categories">
          {categories.map((name) => <button key={name} type="button" aria-pressed={category === name}
            onClick={() => chooseCategory(name)}>{name}</button>)}
        </nav>
      </div>
      {status.hotkeyUnavailable && <p role="status" className="notice">Alt+V is unavailable. Open Liquid Clipboard from the system tray.</p>}
      {error && <p role="alert" className="notice">{error}</p>}
      {history?.notice && <p role="status" className="notice">{history.notice}</p>}
      <div className={preview ? 'history with-preview' : 'history'}>
        {history?.consent === false && state === 'ready' ? (
          <section className="history-state consent" aria-labelledby="consent-title">
            <LockKeyhole size={23} aria-hidden />
            <strong id="consent-title">Enable clipboard history</strong>
            <p>Clipboard items are encrypted on this PC. Capture skips marked items and detected secrets. Pause capture or use private mode at any time.</p>
            <button onClick={() => changePolicy('consent')}>Enable capture</button>
          </section>
        ) : state === 'loading' ? <HistoryState title="Loading history" description="Reading local clipboard items." />
          : state === 'error' ? <HistoryState title="History unavailable" description="Local clipboard history could not be read." />
          : state === 'private' ? <HistoryState title="Private mode" description="Clipboard capture is off and history is hidden." />
          : <>
            {state === 'paused' && <p className="notice" role="status">Clipboard capture is paused.</p>}
            {items.length ? <ul ref={list} className="history-list" aria-label="Clipboard history">
              {items.map((item) => <ClipboardCard key={item.id} item={item} active={selected === item.id}
                copied={copied === item.id} canCopy={history?.canCopy !== false} select={() => setSelected(item.id)}
                preview={() => { setSelected(item.id); setPreview(item.id); }} copy={() => void perform('copy', item)}
                pin={() => void perform('pin', item)} menu={() => setMenu(item.id)} />)}
              {history?.hasMore && <li><button className="setting-row" onClick={history.loadMore}>Load more</button></li>}
            </ul> : <HistoryState title={query || category !== 'All' ? 'No matching items' : 'Your history is empty'}
              description={query || category !== 'All' ? 'Try a different search or category.' : 'Captured clipboard items will appear here.'} />}
          </>}
        {previewDetail && state !== 'private' && <ItemPreview item={previewDetail} close={closePreview} />}
      </div>
      <footer>
        <span className="local"><LockKeyhole size={13} aria-hidden /> Local only</span>
        <span className="footer-shortcuts"><kbd>↑ ↓</kbd> Navigate <kbd>↵</kbd> Copy</span>
        <span className="count">{state === 'private' ? 0 : items.length}{history?.hasMore && state !== 'private' ? '+' : ''} items</span>
      </footer>
      <span className="sr-only" role="status">{copied ? 'Copied to clipboard' : ''}</span>
      {settings && <Overlay title="Settings" close={() => setSettings(false)}>
        <label className="setting-row">Theme<select value={theme} onChange={(event) => setTheme(event.target.value as Theme)}>
          <option value="system">System</option><option value="dark">Dark</option><option value="light">Light</option>
        </select></label>
        <label className="setting-row">Show above other windows <input type="checkbox" checked={status.topmost}
          disabled={!nativeWindow} onChange={() => act('topmost')} /></label>
        <button className="setting-row" disabled={!nativeWindow} onClick={() => act('solid')}>
          {status.glass ? 'Use solid background' : 'Use glass background'}
        </button>
        <button className="setting-row" disabled={!nativeWindow} onClick={() => act('reset')}>Reset window position and size</button>
        {history?.policy && history.consent && (
          <>
            <button className="setting-row" onClick={() => changePolicy(state === 'paused' ? 'resume' : 'pause')}>
              {state === 'paused' ? 'Resume capture' : 'Pause capture'}
            </button>
            <button className="setting-row" onClick={() => changePolicy(state === 'private' ? 'leave-private' : 'private')}>
              {state === 'private' ? 'Leave private mode' : 'Enter private mode'}
            </button>
          </>
        )}
      </Overlay>}
      {menu && <Overlay title="Item actions" close={() => setMenu(undefined)}>
        <button className="setting-row" disabled={history?.canCopy === false} onClick={() => { setMenu(undefined); void perform('copy', menu); }}>Copy</button>
        <button className="setting-row" onClick={() => { setMenu(undefined); setPreview(menu.id); }}>Preview</button>
        <button className="setting-row" onClick={() => { setMenu(undefined); void perform('pin', menu); }}>{menu.pinned ? 'Unpin' : 'Pin'}</button>
        <button className="setting-row" disabled={menu.kind === 'Images' || history?.canCopy === false} onClick={() => { setMenu(undefined); void perform('copy', menu, true); }}>Copy plain text</button>
        {history?.setKind && <label className="setting-row">Category<select defaultValue={menu.kind} onChange={(event) => {
          const value = event.target.value;
          void history.setKind?.(menu.id, value === 'Automatic' ? null : value as ClipboardKind)
            .catch(() => setError('Could not change item category.'));
          setMenu(undefined);
        }}>
          <option value="Automatic">Automatic</option>
          {categories.slice(2).map((name) => <option key={name}>{name}</option>)}
        </select></label>}
        <button className="setting-row danger" onClick={() => { setMenu(undefined); setDeleteItem(menu); }}>Delete</button>
      </Overlay>}
      {deleteItem && state !== 'private' && <Overlay title="Delete clipboard item?" close={() => setDeleteItem(undefined)}>
        <button className="setting-row" onClick={() => setDeleteItem(undefined)}>Cancel</button>
        <button className="setting-row danger" onClick={() => { void perform('remove', deleteItem); setDeleteItem(undefined); }}>Delete item</button>
      </Overlay>}
    </main>
  );
}
