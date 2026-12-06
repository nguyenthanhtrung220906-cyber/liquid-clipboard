import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { useCallback, useEffect, useRef, useState } from 'react';
import type { Category, ClipboardHistory } from './clipboard';

type Page = Pick<ClipboardHistory, 'items' | 'state' | 'consent' | 'notice'> & { nextOffset: number | null };
const initial: Page = { items: [], state: 'loading', nextOffset: null };
const detail: NonNullable<ClipboardHistory['detail']> = (id) => invoke('clipboard_detail', { id });
const preferences: NonNullable<ClipboardHistory['preferences']> = async () => {
  const { excludedApps, retentionCount, retentionDays, retentionMb, notifications } =
    await invoke<Awaited<ReturnType<NonNullable<ClipboardHistory['preferences']>>>>('clipboard_preferences');
  return { excludedApps, retentionCount, retentionDays, retentionMb, notifications };
};

export function useNativeHistory(): ClipboardHistory {
  const [page, setPage] = useState<Page>(initial);
  const [search, setSearch] = useState<{ category: Category; query: string }>({ category: 'All', query: '' });
  const more = useRef<(() => void) | undefined>(undefined);
  const setQuery = useCallback((category: Category, query: string) => {
    setSearch((prior) => prior.category === category && prior.query === query ? prior : { category, query });
  }, []);

  useEffect(() => {
    let active = true;
    let generation = 0;
    let pending = false;
    let nextOffset: number | null = null;
    const request = async (append: boolean) => {
      if (append && (pending || nextOffset === null)) return;
      const token = ++generation;
      pending = true;
      let offset = append ? nextOffset ?? 0 : 0;
      try {
        let next: Page;
        do {
          next = await invoke<Page>('clipboard_page', { offset, ...search });
          if (!active || generation !== token) return;
          offset = next.nextOffset ?? 0;
        } while (next.items.length === 0 && next.nextOffset !== null);
        nextOffset = next.nextOffset;
        setPage((previous) => {
          if (!append || next.state === 'private' || next.state === 'error') return next;
          const ids = new Set(previous.items.map((item) => item.id));
          return { ...next, items: [...previous.items, ...next.items.filter((item) => !ids.has(item.id))] };
        });
      } catch {
        if (active && generation === token) setPage({ ...initial, state: 'error' });
      } finally {
        if (generation === token) pending = false;
      }
    };
    more.current = () => void request(true);
    const subscription = listen('clipboard-updated', () => void request(false));
    void subscription.then(() => request(false), () => request(false));
    return () => {
      active = false;
      more.current = undefined;
      void subscription.then((unsubscribe) => unsubscribe(), () => {});
    };
  }, [search]);

  return {
    ...page,
    hasMore: page.nextOffset !== null,
    setQuery,
    loadMore: () => more.current?.(),
    detail,
    preferences,
    savePreferences: (update) => invoke('clipboard_save_preferences', { update }),
    clear: (preservePins) => invoke('clipboard_clear', { preservePins }),
    copy: (id, plain = false) => invoke('clipboard_copy', { id, plain }),
    pin: (id) => invoke('clipboard_item_action', { id, action: 'pin' }),
    remove: (id) => invoke('clipboard_item_action', { id, action: 'delete' }),
    setKind: (id, kind) => invoke('clipboard_category', { id, kind }),
    policy: (action) => invoke('clipboard_policy', { action }),
  };
}
