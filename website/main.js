/* ============================================================
   Resonance — marketing site behaviour

   Four jobs, in this order:
     1. the ambient plate (a record turning under a light that sweeps),
     2. view switching (one viewport, four views, no scrolling),
     3. the mobile menu (burger, scrim, sheet, focus trap),
     4. the readout counters.

   No dependencies. Everything degrades: without JS the site still shows the
   home view and the real numbers; the ambient plate is simply absent.
   ============================================================ */

(() => {
  'use strict';

  const prefersReducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

  /* ── 1. The ambient plate ──────────────────────────────────────────── */

  /**
   * The plate is a record: a single continuous groove, turning slowly, lit
   * by a filament that sweeps across it. It is drawn rather than filmed, so
   * the page ships no video bytes and the motion is ours.
   *
   * The canvas is rendered at a lower internal resolution than the display
   * and scaled up by CSS. That is deliberate: the plate is a soft, out-of-
   * focus object, and a lower resolution turns a per-frame fill of the whole
   * viewport into a cheap one.
   */
  function buildAmbient(canvas) {
    const ctx = canvas.getContext('2d', { alpha: false });
    if (!ctx) return null;

    const MAX_EDGE = 1600;
    const GROOVE_TURNS = 15;

    let width = 0;
    let height = 0;
    let scale = 1;
    let groove = null;
    let centre = { x: 0, y: 0 };
    let radius = 0;

    /**
     * One Archimedean spiral, built once. `r = r0 + b·θ` with `b` chosen so
     * the grooves sit GROOVE_SPACING apart at the record's outer edge — the
     * same look as a pressed LP, where the groove pitch tightens toward the
     * rim.
     */
    function buildGroove(r) {
      const path = new Path2D();
      const r0 = r * 0.13;
      const b = (r - r0) / (GROOVE_TURNS * Math.PI * 2);
      const step = 0.055;
      const total = GROOVE_TURNS * Math.PI * 2;
      for (let t = 0; t <= total; t += step) {
        const rad = r0 + b * t;
        const x = Math.cos(t) * rad;
        const y = Math.sin(t) * rad;
        if (t === 0) path.moveTo(x, y);
        else path.lineTo(x, y);
      }
      return path;
    }

    function resize() {
      const cssW = window.innerWidth;
      const cssH = window.innerHeight;
      const fit = Math.min(1, MAX_EDGE / Math.max(cssW, cssH));
      width = Math.max(1, Math.round(cssW * fit));
      height = Math.max(1, Math.round(cssH * fit));
      canvas.width = width;
      canvas.height = height;
      scale = width / cssW;

      // The record is parked above and to the right of the content, so its
      // warm label reads as a lamp in the room rather than a glow behind the
      // words. The centre never sits under a paragraph.
      const wide = cssW > 900;
      centre = {
        x: cssW * (wide ? 0.82 : 0.5),
        y: cssH * (wide ? 0.17 : 0.11),
      };
      radius = Math.min(cssW, cssH) * (wide ? 0.95 : 0.92);
      groove = buildGroove(radius);
    }

    function draw(angle, filamentAngle) {
      ctx.setTransform(scale, 0, 0, scale, 0, 0);
      ctx.fillStyle = '#141210';
      ctx.fillRect(0, 0, window.innerWidth, window.innerHeight);

      const cx = centre.x;
      const cy = centre.y;

      // The warm core: the record catching the room light.
      const core = ctx.createRadialGradient(cx, cy, radius * 0.05, cx, cy, radius);
      core.addColorStop(0, 'rgba(232, 164, 58, 0.09)');
      core.addColorStop(0.42, 'rgba(232, 164, 58, 0.03)');
      core.addColorStop(1, 'rgba(232, 164, 58, 0)');
      ctx.fillStyle = core;
      ctx.fillRect(cx - radius, cy - radius, radius * 2, radius * 2);

      // The filament: a warm highlight travelling around the record. It is a
      // radial gradient rather than a rotated band, because a band is cut off
      // by the rectangle it is drawn in and leaves a hard seam wherever the
      // gradient does not fade along that axis.
      const hx = cx + Math.cos(filamentAngle) * radius * 0.62;
      const hy = cy + Math.sin(filamentAngle) * radius * 0.62;
      const hr = radius * 0.44;
      const filament = ctx.createRadialGradient(hx, hy, 0, hx, hy, hr);
      filament.addColorStop(0, 'rgba(240, 186, 106, 0.085)');
      filament.addColorStop(0.45, 'rgba(240, 186, 106, 0.035)');
      filament.addColorStop(1, 'rgba(240, 186, 106, 0)');
      ctx.fillStyle = filament;
      ctx.fillRect(hx - hr, hy - hr, hr * 2, hr * 2);

      // The grooves themselves.
      ctx.save();
      ctx.translate(cx, cy);
      ctx.rotate(angle);
      ctx.strokeStyle = 'rgba(240, 237, 232, 0.05)';
      ctx.lineWidth = 1.15;
      ctx.stroke(groove);

      // The label, and the spindle hole. It is a warm point on the plate,
      // not a sun: at full strength it reads as a blob through the headline.
      const label = ctx.createRadialGradient(
        -radius * 0.03,
        -radius * 0.035,
        radius * 0.005,
        0,
        0,
        radius * 0.085,
      );
      label.addColorStop(0, 'rgba(232, 164, 58, 0.22)');
      label.addColorStop(1, 'rgba(232, 164, 58, 0.06)');
      ctx.fillStyle = label;
      ctx.beginPath();
      ctx.arc(0, 0, radius * 0.085, 0, Math.PI * 2);
      ctx.fill();
      ctx.fillStyle = 'rgba(20, 18, 16, 0.9)';
      ctx.beginPath();
      ctx.arc(0, 0, radius * 0.011, 0, Math.PI * 2);
      ctx.fill();
      ctx.restore();
    }

    resize();
    window.addEventListener('resize', resize, { passive: true });

    const SPIN_PERIOD = 46000;
    const FILAMENT_PERIOD = 19000;
    let raf = 0;
    let running = false;

    function frame(now) {
      if (!running) return;
      const angle = (now / SPIN_PERIOD) * Math.PI * 2;
      const filamentAngle = (now / FILAMENT_PERIOD) * Math.PI * 2;
      draw(angle, filamentAngle);
      raf = requestAnimationFrame(frame);
    }

    function start() {
      if (running || prefersReducedMotion.matches) return;
      running = true;
      raf = requestAnimationFrame(frame);
    }

    function stop() {
      running = false;
      cancelAnimationFrame(raf);
    }

    // A hidden tab has no reason to keep a record turning.
    document.addEventListener('visibilitychange', () => {
      if (document.hidden) stop();
      else start();
    });

    prefersReducedMotion.addEventListener('change', () => {
      if (prefersReducedMotion.matches) {
        stop();
        draw(0.35, 0.6);
      } else {
        start();
      }
    });

    if (prefersReducedMotion.matches) {
      // One frame, and no more: a still record under a still light.
      draw(0.35, 0.6);
    } else {
      start();
    }

    return { stop, start };
  }

  const ambientCanvas = document.querySelector('.ambient__canvas');
  if (ambientCanvas) buildAmbient(ambientCanvas);

  /* ── 2. View switching ─────────────────────────────────────────────── */

  const views = Array.from(document.querySelectorAll('.view'));
  const viewByName = new Map(views.map((v) => [v.id.replace('view-', ''), v]));
  const navLinks = Array.from(document.querySelectorAll('[data-view]'));
  const titles = {
    home: 'Resonance — a private client for your own music server',
    features: 'Features — Resonance',
    privacy: 'Privacy — Resonance',
    download: 'Download — Resonance',
  };

  function showView(name, { push = true } = {}) {
    const view = viewByName.get(name) || viewByName.get('home');
    if (!view) return;

    views.forEach((v) => {
      v.hidden = v !== view;
    });

    navLinks.forEach((link) => {
      const isCurrent = link.dataset.view === view.id.replace('view-', '');
      link.classList.toggle('is-active', isCurrent);
      if (link.classList.contains('navpill__link')) {
        if (isCurrent) link.setAttribute('aria-current', 'page');
        else link.removeAttribute('aria-current');
      }
    });

    document.title = titles[view.id.replace('view-', '')] || titles.home;

    if (push && window.location.hash !== '#' + view.id.replace('view-', '')) {
      window.history.pushState({ view: view.id }, '', '#' + view.id.replace('view-', ''));
    }
  }

  navLinks.forEach((link) => {
    link.addEventListener('click', (event) => {
      event.preventDefault();
      showView(link.dataset.view);
      closeMenu();
      const target = document.querySelector('.stage');
      if (target) target.focus({ preventScroll: true });
    });
  });

  window.addEventListener('popstate', () => {
    const name = window.location.hash.replace('#', '') || 'home';
    showView(name, { push: false });
  });

  /* ── 3. The mobile menu ────────────────────────────────────────────── */

  const burger = document.querySelector('.burger');
  const scrim = document.getElementById('menu-scrim');
  const sheet = document.getElementById('menu-sheet');

  function openMenu() {
    if (!burger || !scrim || !sheet) return;
    burger.setAttribute('aria-expanded', 'true');
    scrim.hidden = false;
    sheet.hidden = false;
    const first = sheet.querySelector('.sheet__link');
    if (first) first.focus();
  }

  function closeMenu() {
    if (!burger || !scrim || !sheet) return;
    if (burger.getAttribute('aria-expanded') !== 'true') return;
    burger.setAttribute('aria-expanded', 'false');
    scrim.hidden = true;
    sheet.hidden = true;
    burger.focus();
  }

  if (burger && scrim && sheet) {
    burger.addEventListener('click', () => {
      const open = burger.getAttribute('aria-expanded') === 'true';
      if (open) closeMenu();
      else openMenu();
    });

    scrim.addEventListener('click', closeMenu);

    document.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        closeMenu();
        return;
      }
      if (event.key !== 'Tab' || sheet.hidden) return;

      // Focus stays inside the sheet while it is open.
      const focusable = sheet.querySelectorAll('a[href]');
      if (focusable.length === 0) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    });

    window.addEventListener('resize', () => {
      if (window.innerWidth > 720) closeMenu();
    });
  }

  /* ── 4. The readout counters ───────────────────────────────────────── */

  const easeOutCubic = (t) => 1 - Math.pow(1 - t, 3);

  function runCounter(element) {
    const target = Number(element.dataset.target || '0');
    const decimals = Number(element.dataset.decimals || '0');

    if (prefersReducedMotion.matches) {
      element.textContent = target.toFixed(decimals);
      return;
    }

    const duration = 1500;
    const delay = 480;
    const start = performance.now() + delay;

    function tick(now) {
      const elapsed = now - start;
      if (elapsed < 0) {
        requestAnimationFrame(tick);
        return;
      }
      const progress = Math.min(1, elapsed / duration);
      const value = target * easeOutCubic(progress);
      element.textContent = value.toFixed(decimals);
      if (progress < 1) requestAnimationFrame(tick);
      else element.textContent = target.toFixed(decimals);
    }

    requestAnimationFrame(tick);
  }

  const counters = Array.from(document.querySelectorAll('.stat__value'));

  function startCounters() {
    counters.forEach((element, index) => {
      const delay = 480 + index * 90;
      window.setTimeout(() => runCounter(element), delay);
    });
  }

  if (counters.length > 0) {
    if ('IntersectionObserver' in window) {
      const observer = new IntersectionObserver(
        (entries) => {
          entries.forEach((entry) => {
            if (!entry.isIntersecting) return;
            observer.disconnect();
            startCounters();
          });
        },
        { threshold: 0.25 },
      );
      observer.observe(counters[0].closest('.readout') || counters[0]);
    } else {
      startCounters();
    }
  }

  /* ── Boot ──────────────────────────────────────────────────────────── */

  const initial = window.location.hash.replace('#', '');
  showView(viewByName.has(initial) ? initial : 'home', { push: false });
})();
