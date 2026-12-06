import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useEffect, useState } from 'react';
import type { ClipboardHistory } from './clipboard';

type Page = Pick<ClipboardHistory, 'items' | 'state' | 'consent' | 'notice'>;
const initial: Page = { items: [], state: 'loading' };

export function useNativeHistory(): ClipboardHistory {
  const [page, setPage] = useState<Page>(initial);
  useEffect(() => {
    let active = true;
    let sequence = 0;
    const update = async () => {
      const request = ++sequence;
      try {
        const next = await invoke<Page>('clipboard_page', { offset: 0 });
        if (active && sequence === request) setPage(next);
      } catch {
        if (active && sequence === request) setPage({ items: [], state: 'error' });
      }
    };
    const subscription = listen('clipboard-updated', () => void update());
    void subscription.then(update, update);
    return () => {
      active = false;
      void subscription.then((unsubscribe) => unsubscribe(), () => {});
    };
  }, []);

  return {
    ...page,
    canCopy: false,
    copy: () => {},
    pin: (id) => invoke('clipboard_item_action', { id, action: 'pin' }),
    remove: (id) => invoke('clipboard_item_action', { id, action: 'delete' }),
    policy: (action) => invoke('clipboard_policy', { action }),
  };
}
