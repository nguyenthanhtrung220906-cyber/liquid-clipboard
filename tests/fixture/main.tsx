import { useState } from 'react';
import { createRoot } from 'react-dom/client';
import { App } from '../../src/App';
import type { ClipboardHistory, ClipboardItem } from '../../src/clipboard';
import { nativeWindow } from '../../src/native';
import '../../src/window.css';

const timestamp = Date.UTC(2026, 11, 6, 10);
const items: ClipboardItem[] = [
  { id: 'prompt', kind: 'Prompt', content: 'Review the layout at narrow widths and check keyboard navigation.', source: 'Notes', createdAt: timestamp, pinned: true },
  { id: 'terminal', kind: 'Terminal', content: 'cargo test --locked --manifest-path src-tauri/Cargo.toml', source: 'Windows Terminal', createdAt: timestamp - 120_000, pinned: false },
  { id: 'code', kind: 'Code', content: '// Đoạn mã thử nghiệm\nconst samples = items.filter((item) => item.pinned);\n'.repeat(12), source: 'Code Editor', createdAt: timestamp - 180_000, pinned: false },
  { id: 'link', kind: 'Link', content: 'https://example.test/a-very-long-path/'.repeat(20), source: 'Browser', createdAt: timestamp - 240_000, pinned: false },
  { id: 'text', kind: 'Text', content: 'Tiếng Việt đầy đủ dấu · 文字 · Ελληνικά · synthetic text', source: 'Notepad', createdAt: timestamp - 300_000, pinned: false },
  { id: 'image', kind: 'Images', content: 'Synthetic color swatches', imageUrl: '/tests/fixture/swatches.svg', source: 'Image Editor', createdAt: timestamp - 360_000, pinned: true },
  { id: 'files', kind: 'Files', content: '2 files · sample-notes.txt, layout-test.png', files: ['C:\\Synthetic\\sample-notes.txt', 'C:\\Synthetic\\layout-test.png'], source: 'File Explorer', createdAt: timestamp - 420_000, pinned: false },
];

function Fixture() {
  const mode = new URLSearchParams(location.search).get('state');
  const [history, setHistory] = useState<ClipboardItem[]>(() => mode === 'empty' ? [] : [
    ...items,
    ...Array.from({ length: 36 }, (_, index) => ({
      ...items[index % items.length],
      id: `fixture-${index}`,
      pinned: false,
      createdAt: timestamp - (index + 10) * 60_000,
    })),
  ]);
  const state = mode === 'private' || mode === 'loading' || mode === 'paused' || mode === 'error' ? mode : 'ready';
  const adapter: ClipboardHistory = {
    state,
    items: history,
    // Copy feedback uses synthetic app state and leaves the Windows clipboard alone.
    copy: () => {},
    pin: (id) => setHistory((current) => current.map((item) => item.id === id ? { ...item, pinned: !item.pinned } : item)),
    remove: (id) => setHistory((current) => current.filter((item) => item.id !== id)),
  };
  return <App history={adapter} nativeWindow={nativeWindow} />;
}

const root = document.getElementById('root');
if (!root) throw new Error('Fixture root is missing');
createRoot(root).render(<Fixture />);
