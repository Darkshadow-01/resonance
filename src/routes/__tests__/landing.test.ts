// @vitest-environment jsdom
import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import { render, cleanup, screen } from '@testing-library/svelte';
import Landing from '$lib/views/Landing.svelte';

/**
 * Landing narrative (ticket 43, design contract §12): the six sections exist
 * in order, the hero carries no protocol jargon and no fabricated claim, and
 * the hero fragment's data reads correctly (no hardcoded track numbers).
 */
describe('Landing (ticket 43)', () => {
  beforeEach(() => {
    cleanup();
  });

  afterEach(() => {
    cleanup();
  });

  const renderLanding = () => render(Landing);

  it('renders the six §12 sections in narrative order', () => {
    renderLanding();

    // Section presence, keyed by heading copy — order matters per §12.
    const expectedOrder = [
      'Your library.', // hero
      'Three beats, every time you sit down.', // listening ritual
      'A client that behaves like it owns the library.', // product promises
      'Six surfaces. Nothing hidden.', // product surfaces
      'Nothing leaves this machine but the requests you allow.', // trust & privacy
      'Three steps, then it stays out of the way.', // connection flow
      'Open your own library.', // closing CTA
    ];

    const positions = expectedOrder.map((text) => {
      const heading = screen.getAllByRole('heading').find((h) => h.textContent?.includes(text));
      expect(heading, `missing section heading: ${text}`).toBeDefined();
      return heading!;
    });

    // Strict document order — compare via compareDocumentPosition.
    for (let i = 0; i < positions.length - 1; i++) {
      const earlier = positions[i]!.compareDocumentPosition(positions[i + 1]!);
      expect(
        earlier & Node.DOCUMENT_POSITION_FOLLOWING,
        `section out of order: "${expectedOrder[i]}" must precede "${expectedOrder[i + 1]}"`,
      ).toBeTruthy();
    }
  });

  it('carries one h1 and no heading-level skips', () => {
    renderLanding();

    const headings = [...document.querySelectorAll('h1,h2,h3')].map((h) => Number(h.tagName[1]));
    expect(headings.filter((n) => n === 1).length).toBe(1);

    // No level is skipped on the way down (h1 → h3 without h2 is an error).
    let previous = 1;
    for (const level of headings) {
      expect(level - previous).toBeLessThanOrEqual(1);
      previous = level;
    }
  });

  it('keeps protocol jargon out of the first viewport (hero)', () => {
    const { container } = renderLanding();

    const hero = container.querySelector('section');
    expect(hero).not.toBeNull();
    const heroText = hero!.textContent ?? '';

    // The trust section (below the fold) explains the protocol; the hero must
    // not assert it.
    expect(heroText).not.toMatch(/subsonic|opensubsonic|\bapi\b/i);
  });

  it('fixes the over-claim: no "not transcodes" anywhere', () => {
    const { container } = renderLanding();

    expect(container.textContent).not.toMatch(/not transcodes/i);
    expect(container.textContent).not.toMatch(/no transcode/i);
    // The honest replacement names the default AND the escape hatch.
    expect(container.textContent).toMatch(/Originals by default/);
    expect(container.textContent).toMatch(/cap the bitrate/i);
  });

  it('renders hero track rows with their real positions (no hardcoded 3)', () => {
    const { container } = renderLanding();

    const hero = container.querySelector('section')!;
    for (const n of ['01', '02', '03']) {
      expect(hero.textContent).toContain(n);
    }
    // The queue block renders each position exactly once; the current row
    // (02) shows the now-playing indicator INSTEAD of its number — the same
    // convention the real player uses.
    const queueText = [...hero.querySelectorAll('.font-mono-num')]
      .map((el) => el.textContent?.trim())
      .filter(Boolean);
    expect(queueText.filter((t) => t === '01').length).toBe(1);
    expect(queueText.filter((t) => t === '03').length).toBe(1);
    expect(hero.querySelectorAll('.now-playing-indicator').length).toBe(1);
  });

  it('drops the decorative waveform (no fabricated data viz)', () => {
    const { container } = renderLanding();

    // The old hero rendered 64 fake sine-derived bars. The motif is now the
    // sleeve + record; a bar-chart fragment must not return.
    const hero = container.querySelector('section')!;
    expect(hero.querySelectorAll('.flex-1.rounded-\\[1px\\]').length).toBe(0);
  });

  it('keeps the record static on the landing (it only spins on /now-playing)', () => {
    const { container } = renderLanding();

    // The disc may be present (seen dry) but never carries the spinning class.
    for (const stage of container.querySelectorAll('.vinyl-stage')) {
      expect(stage.className).not.toContain('vinyl-spinning');
    }
  });

  it('every CTA reaches the login route', () => {
    renderLanding();

    const loginLinks = [...document.querySelectorAll('a[href="/login"]')];
    // Header, hero, closing CTA, footer sign-in.
    expect(loginLinks.length).toBeGreaterThanOrEqual(3);
  });

  it('marks the hero fragment decorative (aria-hidden)', () => {
    const { container } = renderLanding();

    const hero = container.querySelector('section')!;
    const fragments = [...hero.querySelectorAll('.vinyl-stage')].map(
      (el) => el.closest('[aria-hidden="true"]') !== null,
    );
    expect(fragments.length).toBeGreaterThan(0);
    expect(fragments.every(Boolean)).toBe(true);
  });

  it('explains the protocol only in the trust section', () => {
    renderLanding();

    const trust = document.getElementById('trust');
    expect(trust).not.toBeNull();
    expect(trust!.textContent).toMatch(/Subsonic protocol/);
    expect(trust!.textContent).toMatch(/Navidrome/);
  });

  // ── Slice 13: motion ────────────────────────────────────────
  it('stages the hero entrance on the house 40ms rhythm (copy first, mock lands last)', () => {
    renderLanding();

    const h1 = screen.getByRole('heading', { level: 1 });
    expect(h1.className).toContain('animate-fade-in');
    expect(h1.className).toContain('stagger-2');

    // Both "Connect your server" CTAs exist (hero + closing); the hero row is
    // first in document order and carries its stagger step.
    const [heroCta] = screen.getAllByRole('link', { name: /Connect your server/ });
    expect(heroCta!.closest('div')!.className).toContain('stagger-4');

    // The player mock arrives after the copy — same keyframe pair the home
    // shelves use, one step further down the rhythm.
    const mock = document.querySelector('[aria-hidden="true"].animate-fade-in-up')!;
    expect(mock).not.toBeNull();
    expect(mock.className).toContain('stagger-6');
  });

  it('leaves every section visible when IntersectionObserver is absent (no-JS contract)', () => {
    // jsdom ships no IntersectionObserver — exactly the environment the action
    // guards for. If arming leaked into markup, these sections would be hidden
    // with no observer to reveal them.
    expect(typeof IntersectionObserver).toBe('undefined');
    renderLanding();

    for (const id of ['ritual', 'features', 'surfaces', 'trust', 'how']) {
      const section = document.getElementById(id)!;
      expect(section.className, `${id} armed without an observer`).not.toContain('scroll-reveal');
      expect(getComputedStyle(section).opacity).not.toBe('0');
    }
  });

  it('arms the six below-fold sections once, reveals on intersection, then stops', () => {
    // Real IntersectionObserver gives every instance its own callback — the
    // stub must pair them per node, or firing the last-built callback would
    // reveal the wrong section.
    const observed: Array<{ node: Element; fire: (entry: IntersectionObserverEntry) => void }> = [];
    let disconnects = 0;

    class StubIntersectionObserver {
      root = null;
      rootMargin = '';
      threshold = 0;
      cb: IntersectionObserverCallback;
      constructor(cb: IntersectionObserverCallback) {
        this.cb = cb;
      }
      observe(node: Element) {
        const cb = this.cb;
        const self = this as unknown as IntersectionObserver;
        observed.push({ node, fire: (entry) => cb([entry], self) });
      }
      disconnect() {
        disconnects++;
      }
      unobserve() {}
      takeRecords(): IntersectionObserverEntry[] {
        return [];
      }
    }
    vi.stubGlobal('IntersectionObserver', StubIntersectionObserver);

    try {
      renderLanding();

      // Six below-fold sections: ritual, features, surfaces, trust, how, CTA.
      expect(observed).toHaveLength(6);

      const hit = observed.find((o) => o.node.id === 'ritual')!;
      expect(hit).toBeDefined();
      const ritual = hit.node;
      expect(ritual.className).toContain('scroll-reveal');
      expect(ritual.className).not.toContain('is-visible');

      hit.fire({ isIntersecting: true, target: ritual } as IntersectionObserverEntry);
      expect(ritual.className).toContain('is-visible');
      expect(disconnects).toBeGreaterThanOrEqual(1);
    } finally {
      vi.unstubAllGlobals();
    }
  });
});
