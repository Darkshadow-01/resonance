// @vitest-environment jsdom
import { describe, it, expect, vi, beforeAll, beforeEach } from 'vitest';
import { installGlobalErrorHandlers, getErrorLog } from '../errorLog';
import { toast } from '$lib/stores/toast.svelte';

/**
 * Ticket 23 (frontend half) — global `unhandledrejection` / `error` handlers.
 *
 * The install runs ONCE in `beforeAll` (the same module-level idempotency the
 * layout relies on); every test then dispatches real window events and checks
 * the two sinks: a sanitized toast and the local ring buffer. Raw error text
 * must reach neither.
 */
describe('global error handlers (ticket 23F)', () => {
  let addSpy: ReturnType<typeof vi.spyOn>;
  let removeSpy: ReturnType<typeof vi.spyOn>;
  let firstInstall: boolean;
  let secondInstall: boolean;
  // Captured IN beforeAll: vitest clears spy call history between hooks and
  // test bodies, so the registration counts must be read where they happen.
  let rejectionRegistrations = 0;
  let errorRegistrations = 0;
  let removalsOfEither = 0;

  beforeAll(() => {
    addSpy = vi.spyOn(window, 'addEventListener');
    removeSpy = vi.spyOn(window, 'removeEventListener');
    firstInstall = installGlobalErrorHandlers();
    secondInstall = installGlobalErrorHandlers();
    rejectionRegistrations = callsFor(addSpy, 'unhandledrejection').length;
    errorRegistrations = callsFor(addSpy, 'error').length;
    removalsOfEither =
      callsFor(removeSpy, 'unhandledrejection').length + callsFor(removeSpy, 'error').length;
  });

  beforeEach(() => {
    toast.toasts = [];
  });

  function dispatchRejection(reason: unknown) {
    // jsdom's PromiseRejectionEventInit requires `promise` (spec: it is the
    // rejected promise itself) — a never-rejecting stand-in keeps the test
    // free of genuine unhandled rejections.
    window.dispatchEvent(
      new PromiseRejectionEvent('unhandledrejection', { promise: Promise.resolve(), reason }),
    );
  }

  function dispatchError(message: string, error?: unknown) {
    window.dispatchEvent(new ErrorEvent('error', { message, error }));
  }

  const callsFor = (spy: ReturnType<typeof vi.spyOn>, type: string) =>
    spy.mock.calls.filter((c) => c[0] === type);

  it('installs exactly once and never tears the handlers down', () => {
    expect(firstInstall).toBe(true);
    expect(secondInstall).toBe(false); // idempotent: double init registers nothing
    expect(rejectionRegistrations).toBe(1);
    expect(errorRegistrations).toBe(1);
    expect(removalsOfEither).toBe(0);
  });

  it('a rejected promise surfaces a SANITIZED toast and a ring-buffer entry', () => {
    const before = getErrorLog().length;
    dispatchRejection(new Error('stream failed u=alice&t=abc123&password=hunter2'));

    expect(toast.toasts).toHaveLength(1);
    const t = toast.toasts[0]!;
    expect(t.type).toBe('error');
    expect(t.message).toContain('[redacted]');
    expect(t.message).not.toContain('hunter2');
    expect(t.message).not.toContain('alice');

    const log = getErrorLog();
    expect(log).toHaveLength(before + 1);
    const entry = log[log.length - 1]!;
    expect(entry.kind).toBe('unhandledrejection');
    expect(entry.message).toBe(t.message); // one sanitize, both sinks
    expect(entry.time).toBeGreaterThan(0);
  });

  it("window 'error' takes the same path — toast + buffer, redacted", () => {
    const before = getErrorLog().length;
    dispatchError('Uncaught Error: token=supersecret', new Error('boom t=deadbeef'));

    expect(toast.toasts).toHaveLength(1);
    expect(toast.toasts[0]!.message).toContain('[redacted]');
    expect(toast.toasts[0]!.message).not.toContain('supersecret');
    expect(toast.toasts[0]!.message).not.toContain('deadbeef');

    const log = getErrorLog();
    expect(log).toHaveLength(before + 1);
    expect(log[log.length - 1]!.kind).toBe('error');
  });

  it('a reasonless rejection still yields useful fixed copy (no "undefined")', () => {
    dispatchRejection(undefined);
    expect(toast.toasts).toHaveLength(1);
    expect(toast.toasts[0]!.message).toBe('Unhandled promise rejection');
  });

  it('an error event with no Error object falls back to its message', () => {
    dispatchError('Script error.');
    expect(toast.toasts).toHaveLength(1);
    expect(toast.toasts[0]!.message).toBe('Script error.');
  });

  it('the ring buffer keeps the newest 50 entries and evicts the oldest', () => {
    for (let i = 0; i < 60; i++) dispatchRejection(new Error(`burst ${i}`));

    const log = getErrorLog();
    expect(log).toHaveLength(50);
    // 60 pushes always evict the first 10 of the burst, whatever came before.
    expect(log[0]!.message).toContain('burst 10');
    expect(log.some((e) => e.message.includes('burst 0'))).toBe(false);
    expect(log[log.length - 1]!.message).toContain('burst 59');
  });

  it('getErrorLog returns copies — consumers cannot corrupt the ring', () => {
    const log = getErrorLog();
    log.push({ time: 0, kind: 'error', message: 'forged' });
    expect(getErrorLog().some((e) => e.message === 'forged')).toBe(false);
  });
});
