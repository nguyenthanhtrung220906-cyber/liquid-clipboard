import { createRoot } from 'react-dom/client';
import { App } from './App';
import { nativeWindow } from './native';
import './window.css';

const root = document.getElementById('root');
if (!root) throw new Error('Application root is missing');
createRoot(root).render(<App nativeWindow={nativeWindow} />);
