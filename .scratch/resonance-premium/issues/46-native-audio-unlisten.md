# 46 — NativeAudioController drops the state listener on every track change

Type: bug
Status: resolved
Priority: P1
Owner: engineering-senior-developer
Blocked by: -

## Problem

`NativeAudioController.setSrc` stores the value returned by `addStateListener`
and unregisters the previous listener with an optional **call**:

- `src/lib/stores/audio_controller.ts:246` — `this._unlisten = await addStateListener(…)`
- `src/lib/stores/audio_controller.ts:241` — `this._unlisten?.();`

The field is typed `(() => void) | null`, and the plugin's own
`dist-js/index.d.ts:38` declares `addStateListener(…): Promise<() => void>` —
but the installed implementation
(`tauri-plugin-native-audio-api/dist-js/index.mjs` →
`addPluginListener`) returns a **`PluginListener` object** with an
`.unregister()` method (`@tauri-apps/api/core.js:161`, jsdoc: "The listener
object to stop listening to the events"). It is not callable.

So the first `setSrc` succeeds, and the second one — the very next track the
user plays on the phone layout (below 768px the layout swaps `<audio>` for
this plugin: `src/routes/+layout.svelte:109-118`) — throws
`TypeError: this._unlisten is not a function`, which `setSrc`'s own
`catch` (`audio_controller.ts:268-275`) converts into an `error` event:
console error + "Could not load audio source" toast, no playback.

Unit tests do not catch it because `audio_controller.test.ts` mocks
`addStateListener` to return a function — the shape the types promise, not
the shape the runtime delivers.

## Evidence

- `grep addPluginListener node_modules/@tauri-apps/api/core.js` → returns
  `new PluginListener(plugin, event, handler.id)`.
- `grep addStateListener node_modules/tauri-plugin-native-audio-api/dist-js/index.mjs`
  → `addPluginListener(PLUGIN_NAME, STATE_EVENT, handler)`.
- Order proof from the e2e shim's native-audio timeline (the same registration
  path): `set_source → play → register_listener`, i.e. the player does not
  await `setSrc` (the `AudioController` interface declares it `void`).

## Files to change

`src/lib/stores/audio_controller.ts`,
`src/lib/stores/__tests__/audio_controller.test.ts`

## Implementation approach

Normalize whatever the plugin returns at the assignment site — accept a
function, or wrap `.unregister()` — instead of trusting the plugin's
declaration:

```ts
const unlisten = (await addStateListener(handler)) as unknown;
this._unlisten =
  typeof unlisten === 'function'
    ? (unlisten as () => void)
    : () => void (unlisten as { unregister?: () => Promise<unknown> }).unregister?.();
```

Also call it defensively in `dispose`/on controller swap if one exists
(`player.setController`) so listeners do not accumulate across the 768px
crossing.

## Acceptance criteria

- A second `setSrc` on the same controller neither throws nor emits `error`.
- The first listener is unregistered (`.unregister()` called) before the new
  one is registered.
- The test mocks return the **runtime** shape (a `PluginListener`-like
  object), so the suite can no longer be green on a fiction.

## Tests required

A vitest case in `audio_controller.test.ts`: register a listener object with
a spy `unregister`, call `setSrc` twice, assert no `error` emission and that
`unregister` was called once.

## Resolution

Fixed in `audio_controller.ts` + `player.svelte.ts`, tests made incapable of
green-on-fiction.

- **Normalization at the assignment site** (`setSrc`): the awaited handle is
  `unknown`; a function is kept as-is, anything else is wrapped as
  `() => handle.unregister?.()`. Both the .d.ts-declared shape and the
  runtime `PluginListener` shape now work — a second `setSrc` unregisters the
  old listener instead of throwing `TypeError`.
- **`dispose()` added** to `NativeAudioController` (optional on the
  `AudioController` interface; the HTML controller owns nothing). The player
  calls it in `setController` right after pausing the outgoing backend, so a
  768px crossing can no longer accumulate plugin-side handlers feeding a
  discarded controller.
- **Mocks now return the runtime shape**: `audio_controller.test.ts`,
  `player.test.ts` (both the wholesale plugin mock and the state-listener
  override) return `{ unregister }`, not a bare function — the suite cannot
  pass on the fiction the .d.ts declares.

New tests (4):

1. `second setSrc unregisters the first listener instead of throwing` — no
   `error` emission, `unregister` called exactly once on the first handle,
   never on the second, and order proves release happens **before** the next
   registration (`register-1 → unregister-1 → register-2`).
2. `still accepts the function shape the plugin .d.ts declares` — forward
   compatibility if the plugin ever fixes its return type.
3. `dispose releases the registered listener and is idempotent`.
4. `player.test.ts`: `setController disposes the outgoing controller before
   rebinding`.

**Mutation-verified**: reverting the normalization to the old
`handle as () => void` makes tests 1–3 fail (3 failed | 16 passed); restoring
it returns 19/19 green. Queued `mockImplementationOnce` is used deliberately —
a permanent `mockImplementation` would leak past `vi.clearAllMocks()`.

Gates: format 0 · lint 0 · check 0/0 · vitest 102 files / 1486 tests ·
playwright 147 passed.
