import js from '@eslint/js';
import ts from 'typescript-eslint';
import svelte from 'eslint-plugin-svelte';
import prettier from 'eslint-config-prettier';
import globals from 'globals';

// ---------------------------------------------------------------------------
// CS-5 guard: no raw error text at logging/UI sinks.
//
// `sanitizeErrorMessage` / `redactAuthInText` (src/lib/utils/redact.ts) are
// the choke point for error text leaving the app. This local rule keeps new
// code from bypassing it: a `console.*` argument — or a toast's
// `message`/`title` — may not read a caught error (try/catch binding or
// `.catch()` callback parameter) or any `.message` property unless the value
// is wrapped in a reductor call.
//
// Scope resolution decides what counts as a caught error, not variable
// naming: renaming `e` to `error` neither dodges the rule nor triggers it on
// sanitized strings. Redaction is idempotent, so wrapping an already-safe
// value is always accepted — the rule cannot block legitimate safe logging
// (static strings, safe categories, numbers, already-sanitized values).
// ---------------------------------------------------------------------------

/** Calls whose entire subtree is safe to emit. */
const REDACTORS = new Set(['sanitizeErrorMessage', 'redactAuthInText']);

const noRawErrorText = {
  meta: {
    type: 'problem',
    docs: {
      description:
        'forbid caught-error text reaching console/toast sinks without sanitizeErrorMessage(...)',
    },
    schema: [],
    messages: {
      raw: 'Raw error text at a {{sink}} sink — wrap it in sanitizeErrorMessage(...) (idempotent).',
    },
  },
  create(context) {
    const sourceCode = context.sourceCode;
    /** Already-reported nodes: guards against double visits (shorthand props). */
    const reported = new Set();

    const isFunction = (n) =>
      n.type === 'FunctionExpression' || n.type === 'ArrowFunctionExpression';

    /** Is `fn` the callback of a `.catch(...)` call? Its parameters hold errors. */
    const isCatchCallback = (fn) => {
      const p = fn.parent;
      return (
        p?.type === 'CallExpression' &&
        p.callee.type === 'MemberExpression' &&
        p.callee.property.name === 'catch' &&
        p.arguments[0] === fn
      );
    };

    /** Does this identifier resolve to a caught error (try/catch or `.catch`)? */
    const isCaughtError = (id) => {
      let scope = sourceCode.getScope(id);
      let variable = null;
      while (scope && !variable) {
        variable = scope.set.get(id.name);
        scope = scope.upper;
      }
      if (!variable) return false;
      return variable.defs.some((def) => {
        if (def.type === 'CatchClause') return true;
        if (def.type !== 'Parameter') return false;
        // A `.catch((err) => …)` callback parameter: walk from the pattern up
        // to the enclosing function, then check how that function is called.
        let node = def.name;
        while (node && !isFunction(node)) node = node.parent;
        return node ? isCatchCallback(node) : false;
      });
    };

    const isReductorCall = (n) =>
      n.type === 'CallExpression' && n.callee.type === 'Identifier' && REDACTORS.has(n.callee.name);

    const isMessageMember = (n) =>
      n.type === 'MemberExpression' &&
      !n.computed &&
      n.property.type === 'Identifier' &&
      n.property.name === 'message';

    /** Report raw error text under `root`; a reductor call stops the descent. */
    function scan(node, sink) {
      if (!node || typeof node.type !== 'string') return;
      if (isReductorCall(node)) return;
      if (isMessageMember(node) || (node.type === 'Identifier' && isCaughtError(node))) {
        if (!reported.has(node)) {
          reported.add(node);
          context.report({ node, messageId: 'raw', data: { sink } });
        }
        return; // `e` inside an already-reported `e.message` is not a second finding
      }
      for (const key of Object.keys(node)) {
        if (key === 'parent') continue;
        const child = node[key];
        if (Array.isArray(child)) {
          for (const c of child) scan(c, sink);
        } else if (child && typeof child === 'object') {
          scan(child, sink);
        }
      }
    }

    return {
      CallExpression(node) {
        const callee = node.callee;
        if (callee.type !== 'MemberExpression') return;
        if (callee.object.type === 'Identifier' && callee.object.name === 'console') {
          for (const arg of node.arguments) scan(arg, 'console');
          return;
        }
        if (callee.property.type === 'Identifier' && callee.property.name === 'showToast') {
          for (const arg of node.arguments) {
            if (arg.type !== 'ObjectExpression') {
              scan(arg, 'toast');
              continue;
            }
            for (const prop of arg.properties) {
              if (prop.type !== 'Property' || prop.computed) continue;
              const key = prop.key.type === 'Identifier' ? prop.key.name : '';
              if (key === 'message' || key === 'title') scan(prop.value, 'toast');
            }
          }
        }
      },
    };
  },
};

/** Local flat-config plugin — no new dependency. */
const redactPlugin = { rules: { 'no-raw-error-text': noRawErrorText } };

// ---------------------------------------------------------------------------
// Ticket 27 — design-system enforcement (design/*).
//
// Two source-text rules over `.svelte`: components may not carry raw hex
// colours (colour lives in src/design-tokens.css as tokens) nor
// `transition-all` (the curated transition utilities — transition-colors /
// -opacity / -transform — carry their timing via duration-fast|base|slow).
// Comments are blanked to same-length spaces first, so prose may still name
// a hex or quote the banned class without tripping the rule.
// ---------------------------------------------------------------------------

/** Blank block, line and HTML comments, preserving offsets. */
const blankComments = (code) =>
  code
    .replace(/\/\*[\s\S]*?\*\/|<!--[\s\S]*?-->/g, (m) => m.replace(/[^\n]/g, ' '))
    .replace(/([^:]|^)\/\/[^\n]*/g, (m) => m.replace(/[^\n]/g, ' '));

const noRawHex = {
  meta: {
    type: 'problem',
    docs: { description: 'forbid raw hex colours in components — use design tokens' },
    schema: [],
    messages: {
      raw: 'Raw hex colour {{hex}} — use a token from src/design-tokens.css (var(--…)).',
    },
  },
  create(context) {
    return {
      Program(node) {
        for (const m of blankComments(context.sourceCode.text).matchAll(/#[\da-fA-F]{3,8}\b/g)) {
          context.report({ node, messageId: 'raw', data: { hex: m[0] } });
        }
      },
    };
  },
};

const noTransitionAll = {
  meta: {
    type: 'problem',
    docs: { description: 'forbid transition-all — use the curated transition utilities' },
    schema: [],
    messages: {
      all: '`transition-all` is banned — use transition-colors/opacity/transform, timed by duration-fast|base|slow.',
    },
  },
  create(context) {
    return {
      Program(node) {
        const code = blankComments(context.sourceCode.text);
        if (/\btransition-all\b/.test(code) || /\btransition(?:-property)?:\s*all\b/.test(code)) {
          context.report({ node, messageId: 'all' });
        }
      },
    };
  },
};

/** Local flat-config plugin — no new dependency. */
const designPlugin = { rules: { 'no-raw-hex': noRawHex, 'no-transition-all': noTransitionAll } };

// Exported so `src/lib/utils/__tests__/eslint-rules.test.ts` can run each rule
// through ESLint's own `Linter` — a config entry alone proves the rule is
// *wired*, not that it *fires* (or stays quiet on a comment that names a hex).
export { designPlugin, redactPlugin };

export default [
  {
    ignores: [
      'build/',
      '.svelte-kit/',
      'src-tauri/',
      'dist/',
      'node_modules/',
      // Vendored agent/skill content, same status as .opencode/: not project
      // source, and upstream SKILL.md bundles ship example scripts written
      // against other runtimes (p5.js globals in algorithmic-art's template)
      // that have no business in this repo's lint gate.
      '.opencode/',
      '.agents/',
      '.claude/',
      'test-results/',
      'playwright-report/',
    ],
  },
  js.configs.recommended,
  ...ts.configs.recommended,
  ...svelte.configs['flat/recommended'],
  prettier,
  // Ensure Svelte parser is used for .svelte files
  {
    files: ['**/*.svelte'],
    languageOptions: {
      parser: svelte.parser,
      parserOptions: {
        parser: ts.parser,
      },
    },
  },
  // .svelte.ts files use Svelte 5 runes — use svelte-eslint-parser with TS parser
  {
    files: ['**/*.svelte.ts'],
    languageOptions: {
      parser: svelte.parser,
      parserOptions: {
        parser: ts.parser,
      },
    },
  },
  {
    files: ['**/*.ts', '**/*.svelte', '**/*.svelte.ts'],
    rules: {
      '@typescript-eslint/no-unused-vars': ['error', { argsIgnorePattern: '^_' }],
      '@typescript-eslint/no-explicit-any': 'warn',
    },
  },
  {
    // `.svelte` script blocks are not matched by typescript-eslint's
    // `no-undef`-off override (that targets `**/*.ts`), so browser globals must
    // be declared explicitly or every DOM type/function is a false positive.
    // `globals.browser` is the canonical ESLint set — the hand-maintained
    // allow-list below is kept as the project's explicit statement of intent
    // and merged on top of it.
    files: ['**/*.svelte'],
    languageOptions: {
      globals: {
        ...globals.browser,
        console: 'readonly',
        Event: 'readonly',
        window: 'readonly',
        document: 'readonly',
        setTimeout: 'readonly',
        clearTimeout: 'readonly',
        setInterval: 'readonly',
        clearInterval: 'readonly',
        sessionStorage: 'readonly',
        HTMLAudioElement: 'readonly',
        URL: 'readonly',
        KeyboardEvent: 'readonly',
        MouseEvent: 'readonly',
        HTMLInputElement: 'readonly',
        HTMLTextAreaElement: 'readonly',
        navigator: 'readonly',
        HTMLElement: 'readonly',
        localStorage: 'readonly',
        File: 'readonly',
        DragEvent: 'readonly',
        MutationObserver: 'readonly',
        IntersectionObserver: 'readonly',
        ResizeObserver: 'readonly',
        requestAnimationFrame: 'readonly',
        cancelAnimationFrame: 'readonly',
      },
    },
    rules: {
      'svelte/no-at-html-tags': 'warn',
      'svelte/no-target-blank': 'error',
      'svelte/require-each-key': 'warn',
      'svelte/no-navigation-without-resolve': 'off',
      'svelte/prefer-writable-derived': 'warn',
    },
  },
  {
    files: ['**/*.test.ts', '**/*.spec.ts'],
    languageOptions: {
      globals: {
        process: 'readonly',
        vi: 'readonly',
        describe: 'readonly',
        it: 'readonly',
        expect: 'readonly',
        beforeEach: 'readonly',
        afterEach: 'readonly',
      },
    },
  },
  {
    files: ['**/keyboardShortcuts.ts'],
    rules: {
      'svelte/no-navigation-without-resolve': 'off',
    },
  },
  {
    files: ['**/*.js', '**/*.mjs'],
    languageOptions: {
      globals: {
        process: 'readonly',
        console: 'readonly',
        setTimeout: 'readonly',
        clearTimeout: 'readonly',
      },
    },
  },
  {
    // The setup file runs under jsdom for component tests (it restores the
    // shadowed `document.activeElement` there) and under node for pure unit
    // tests, hence its own `typeof document` guard.
    files: ['vitest-setup.js'],
    languageOptions: {
      globals: {
        document: 'readonly',
      },
    },
  },
  {
    // The marketing site (website/) is plain browser JavaScript — a classic
    // script with no build step, not part of the app bundle.
    files: ['website/**/*.js'],
    languageOptions: {
      sourceType: 'script',
      globals: {
        ...globals.browser,
      },
    },
  },
  {
    // Its verification script runs under Node, as an ES module. The browser
    // globals are here too because the callbacks passed to `page.evaluate()`
    // are serialised and run inside the page, where `document` exists.
    files: ['website/**/*.mjs'],
    languageOptions: {
      sourceType: 'module',
      globals: {
        ...globals.node,
        ...globals.browser,
      },
    },
  },
  // CS-5: block new raw error text at console/toast sinks (rule above).
  { plugins: { redact: redactPlugin } },
  {
    files: ['**/*.ts', '**/*.svelte', '**/*.svelte.ts'],
    rules: { 'redact/no-raw-error-text': 'error' },
  },
  {
    // Tests assert on caught values directly and may print diagnostics —
    // the guard is for shipped code, so tests are exempt.
    files: ['**/*.test.ts', '**/*.spec.ts'],
    rules: { 'redact/no-raw-error-text': 'off' },
  },
  // T27: design-system rules — components only (tokens CSS owns hex by design).
  { plugins: { design: designPlugin } },
  {
    files: ['**/*.svelte'],
    rules: { 'design/no-raw-hex': 'error', 'design/no-transition-all': 'error' },
  },
];
