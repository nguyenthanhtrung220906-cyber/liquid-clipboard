import { createRoot } from 'react-dom/client';
import { App } from './App';
import { nativeWindow } from './native';
import { useNativeHistory } from './useNativeHistory';
import './window.css';

const root = document.getElementById('root');
if (!root) throw new Error('Application root is missing');
function NativeApp() {
  const history = useNativeHistory();
  return <App nativeWindow={nativeWindow} history={history} />;
}

createRoot(root).render(nativeWindow ? <NativeApp /> : <App />);
