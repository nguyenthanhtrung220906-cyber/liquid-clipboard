import tseslint from 'typescript-eslint';

export default [
  { ignores: ['artifacts/**', 'dist/**', 'src-tauri/target/**', 'src-tauri/gen/**'] },
  ...tseslint.configs.recommended,
];
