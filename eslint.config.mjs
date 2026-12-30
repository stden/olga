const CORE_RULES = {
  eqeqeq: ['error', 'always', { null: 'ignore' }],
  'no-const-assign': 'error',
  'no-constant-condition': 'error',
  'no-dupe-args': 'error',
  'no-dupe-keys': 'error',
  'no-duplicate-case': 'error',
  'no-empty': ['error', { allowEmptyCatch: false }],
  'no-eval': 'error',
  'no-func-assign': 'error',
  'no-implied-eval': 'error',
  'no-irregular-whitespace': 'error',
  'no-redeclare': 'error',
  'no-undef': 'error',
  'no-unreachable': 'error',
  'no-unused-vars': [
    'error',
    { argsIgnorePattern: '^_', varsIgnorePattern: '^_', caughtErrorsIgnorePattern: '^_', ignoreRestSiblings: true },
  ],
  'no-var': 'error',
  'prefer-const': 'error',
  'use-isnan': 'error',
  'valid-typeof': 'error',
};

const BROWSER_GLOBALS = {
  clearTimeout: 'readonly',
  console: 'readonly',
  document: 'readonly',
  Event: 'readonly',
  IntersectionObserver: 'readonly',
  Option: 'readonly',
  setTimeout: 'readonly',
  URL: 'readonly',
  window: 'readonly',
};

const BROWSER_DOM_RULES = {
  ...CORE_RULES,
  'no-restricted-properties': [
    'error',
    { property: 'innerHTML', message: 'Use textContent and DOM APIs instead of innerHTML (XSS/CSP safety).' },
    { property: 'outerHTML', message: 'Use DOM APIs instead of outerHTML (XSS/CSP safety).' },
  ],
};

const NODE_GLOBALS = {
  AbortController: 'readonly',
  AbortSignal: 'readonly',
  Blob: 'readonly',
  Buffer: 'readonly',
  clearInterval: 'readonly',
  clearTimeout: 'readonly',
  console: 'readonly',
  fetch: 'readonly',
  FormData: 'readonly',
  process: 'readonly',
  setInterval: 'readonly',
  setTimeout: 'readonly',
  URL: 'readonly',
};

export default [
  {
    ignores: [
      'assets/**',
      'guides/**',
      'node_modules/**',
      'analytics.min.js',
      'app.min.js',
      'tools.min.js',
      'docs/**',
      '.lighthouseci/**',
      'scripts/*/target/**',
    ],
  },
  {
    files: ['app.js', 'tools.js', 'scripts/holiday.js', 'scripts/home.js', 'scripts/section-meta.js', 'scripts/tools-loader.js'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'module',
      globals: BROWSER_GLOBALS,
    },
    rules: BROWSER_DOM_RULES,
  },
  {
    files: ['contact-config.js', 'registration.js', 'scripts/analytics.js', 'scripts/lazy-media.js'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'script',
      globals: BROWSER_GLOBALS,
    },
    rules: BROWSER_DOM_RULES,
  },
  {
    files: ['lighthouserc.cjs'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'commonjs',
      globals: { ...NODE_GLOBALS, module: 'readonly' },
    },
    rules: CORE_RULES,
  },
  {
    files: ['mcp-server/**/*.mjs', 'scripts/**/*.mjs', 'eslint.config.mjs', 'playwright.config.js'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'module',
      globals: NODE_GLOBALS,
    },
    rules: CORE_RULES,
  },
  {
    files: ['tests/**/*.mjs', 'tests/**/*.js'],
    languageOptions: {
      ecmaVersion: 'latest',
      sourceType: 'module',
      globals: { ...NODE_GLOBALS, ...BROWSER_GLOBALS },
    },
    rules: CORE_RULES,
  },
];
