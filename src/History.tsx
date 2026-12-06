import {
  Check, Clipboard, Code2, File, FileText, Image, Link2, MessageSquare, MoreHorizontal, Pin,
  Search, Terminal, X,
} from 'lucide-react';
import { useEffect, useRef, type ReactNode } from 'react';
import type { ClipboardItem, ClipboardKind } from './clipboard';

const typeIcons = {
  Prompt: MessageSquare, Terminal, Code: Code2, Link: Link2, Text: FileText, Images: Image, Files: File,
};
const typeLabels: Record<ClipboardKind, string> = {
  Prompt: 'Prompt', Terminal: 'Terminal', Code: 'Code', Link: 'Link', Text: 'Text', Images: 'Image', Files: 'Files',
};

function timestamp(time: number) {
  const elapsed = Math.floor((Date.now() - time) / 60_000);
  if (elapsed < 1) return 'Just now';
  if (elapsed < 60) return `${elapsed} min ago`;
  const hours = Math.floor(elapsed / 60);
  if (hours < 24) return `${hours} hr ago`;
  return new Intl.DateTimeFormat(undefined, { month: 'short', day: 'numeric' }).format(time);
}

export function ClipboardCard({ item, active, copied, canCopy, select, preview, copy, pin, menu }: {
  item: ClipboardItem;
  active: boolean;
  copied: boolean;
  canCopy: boolean;
  select(): void;
  preview(): void;
  copy(): void;
  pin(): void;
  menu(): void;
}) {
  const Icon = typeIcons[item.kind];
  return (
    <li className="clipboard-row" data-selected={active} onContextMenu={(event) => { event.preventDefault(); menu(); }}>
      <article aria-label={`${typeLabels[item.kind]} from ${item.source}`}>
        <div className="row-meta">
          <span className="type"><Icon size={14} aria-hidden />{typeLabels[item.kind]}</span>
          <time dateTime={new Date(item.createdAt).toISOString()}>{timestamp(item.createdAt)}</time>
          <button className="icon-button pin-button" aria-label={item.pinned ? 'Unpin item' : 'Pin item'}
            aria-pressed={item.pinned} onClick={pin}><Pin size={15} aria-hidden /></button>
        </div>
        <button className={`snippet ${item.kind === 'Code' || item.kind === 'Terminal' ? 'mono' : ''}`}
          data-item-id={item.id} aria-current={active ? 'true' : undefined}
          onFocus={select} onClick={preview}>
          {item.imageUrl && <img src={item.imageUrl} alt="" />}
          <span>{item.content || typeLabels[item.kind]}</span>
        </button>
        <div className="row-actions">
          <span className="source" title={item.source}>{item.source}</span>
          <button className="copy-button" disabled={!canCopy} onClick={copy}>{copied ? <Check size={14} aria-hidden /> : <Clipboard size={14} aria-hidden />}{copied ? 'Copied' : 'Copy'}</button>
          <button className="icon-button" aria-label="Item actions" onClick={menu}><MoreHorizontal size={17} aria-hidden /></button>
        </div>
      </article>
    </li>
  );
}

export function ItemPreview({ item, close }: { item: ClipboardItem; close(): void }) {
  const closeRef = useRef<HTMLButtonElement>(null);
  useEffect(() => { closeRef.current?.focus(); }, [item.id]);
  return (
    <section className="preview" aria-labelledby="preview-title">
      <div className="preview-header"><div><h2 id="preview-title">{typeLabels[item.kind]} preview</h2><span>{item.source}</span></div>
        <button ref={closeRef} className="icon-button" aria-label="Close preview" onClick={close}><X size={17} aria-hidden /></button>
      </div>
      <div className="preview-body">
        {item.imageUrl && <img src={item.imageUrl} alt={item.content} />}
        {item.files
          ? <ul>{item.files.map((file) => <li key={file}>{file}</li>)}</ul>
          : !item.imageUrl && <pre className={item.kind === 'Code' || item.kind === 'Terminal' ? 'mono' : ''}>{item.content}</pre>}
      </div>
    </section>
  );
}

export function Overlay({ title, close, children }: { title: string; close(): void; children: ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => { dialog.current?.showModal(); }, []);
  return (
    <dialog ref={dialog} aria-labelledby="dialog-title" onCancel={(event) => { event.preventDefault(); close(); }}>
      <div className="preview-header"><h2 id="dialog-title">{title}</h2><button className="icon-button" aria-label="Close dialog" onClick={close}><X size={17} aria-hidden /></button></div>
      <div className="dialog-content">{children}</div>
    </dialog>
  );
}

export function HistoryState({ title, description }: { title: string; description: string }) {
  return <div className="history-state" role="status"><Search size={23} aria-hidden /><strong>{title}</strong><p>{description}</p></div>;
}
