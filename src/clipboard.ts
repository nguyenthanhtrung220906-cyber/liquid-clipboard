export const categories = ['All', 'Pinned', 'Prompt', 'Terminal', 'Code', 'Link', 'Text', 'Images', 'Files'] as const;
export type Category = typeof categories[number];
export type ClipboardKind = Exclude<Category, 'All' | 'Pinned'>;

export interface ClipboardItem {
  id: string;
  kind: ClipboardKind;
  content: string;
  source: string;
  createdAt: number;
  pinned: boolean;
  imageUrl?: string;
  files?: string[];
}

export interface ClipboardHistory {
  items: ClipboardItem[];
  state: 'ready' | 'loading' | 'error' | 'paused' | 'private';
  copy(id: string, plain?: boolean): void | Promise<void>;
  pin(id: string): void | Promise<void>;
  remove(id: string): void | Promise<void>;
  consent?: boolean;
  notice?: string | null;
  canCopy?: boolean;
  policy?(action: 'consent' | 'pause' | 'resume' | 'private' | 'leave-private'): Promise<void>;
  setQuery?(category: Category, query: string): void;
  loadMore?(): void;
  hasMore?: boolean;
  detail?(id: string): Promise<Pick<ClipboardItem, 'content' | 'files' | 'imageUrl'>>;
  setKind?(id: string, kind: ClipboardKind | null): Promise<void>;
  preferences?(): Promise<PrivacySettings>;
  savePreferences?(update: PrivacySettings): Promise<void>;
  clear?(preservePins: boolean): Promise<void>;
}

export interface PrivacySettings {
  excludedApps: string[];
  retentionCount: number;
  retentionDays: number;
  retentionMb: number;
  notifications: boolean;
}

export function filterHistory(items: ClipboardItem[], category: Category, query: string) {
  const term = query.trim().toLocaleLowerCase();
  return items.filter((item) => {
    const categoryMatches = category === 'All' || (category === 'Pinned' ? item.pinned : item.kind === category);
    return categoryMatches && (!term || [item.content, item.kind, item.source].some(
      (field) => field.toLocaleLowerCase().includes(term),
    ));
  });
}
