import assert from 'node:assert/strict';
import { readFile } from 'node:fs/promises';
import { test } from 'node:test';
import { Script } from 'node:vm';
import { createRequire } from 'node:module';
import { renderToStaticMarkup } from 'react-dom/server';
import ts from 'typescript';

test('the application shell renders the product heading', async () => {
  const source = await readFile(new URL('../src/App.tsx', import.meta.url), 'utf8');
  const { outputText } = ts.transpileModule(source, {
    fileName: 'App.tsx',
    compilerOptions: { jsx: ts.JsxEmit.ReactJSX, module: ts.ModuleKind.CommonJS },
  });
  const exports = {};
  new Script(outputText, { filename: 'App.tsx' }).runInNewContext({
    exports,
    require: createRequire(import.meta.url),
  });
  const React = createRequire(import.meta.url)('react');
  assert.match(renderToStaticMarkup(React.createElement(exports.App)), /<h1[^>]*>Liquid Clipboard<\/h1>/);
});
