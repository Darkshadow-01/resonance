/* ============================================================
   Resonance — site verification

   Serves ./website over http and drives it in a real browser:
     · one viewport, no scrollbar, at every breakpoint we claim
     · the four views switch, and the readout lands on its real numbers
     · axe finds nothing
     · screenshots land in website/.screenshots/

   Run: node website/scripts/verify.mjs
   ============================================================ */

import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { mkdir } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { chromium } from 'playwright';
import AxeBuilder from '@axe-core/playwright';

const root = fileURLToPath(new URL('..', import.meta.url));
const shots = join(root, '.screenshots');

const TYPES = {
  '.html': 'text/html; charset=utf-8',
  '.css': 'text/css; charset=utf-8',
  '.js': 'text/javascript; charset=utf-8',
  '.svg': 'image/svg+xml',
  '.woff2': 'font/woff2',
};

function serve() {
  const server = createServer(async (req, res) => {
    const path = decodeURIComponent((req.url || '/').split('?')[0]);
    const rel = normalize(path === '/' ? '/index.html' : path).replace(/^(\.\.[/\\])+/, '');
    try {
      const body = await readFile(join(root, rel));
      res.writeHead(200, { 'content-type': TYPES[extname(rel)] || 'application/octet-stream' });
      res.end(body);
    } catch {
      res.writeHead(404).end('not found');
    }
  });
  return new Promise((resolve) => {
    server.listen(0, '127.0.0.1', () => resolve({ server, port: server.address().port }));
  });
}

const VIEWPORTS = [
  { name: 'desktop', width: 1280, height: 800 },
  { name: 'wide', width: 1920, height: 1080 },
  { name: 'laptop', width: 1440, height: 900 },
  { name: 'tablet', width: 834, height: 1112 },
  { name: 'phone', width: 390, height: 844 },
  { name: 'short', width: 1280, height: 620 },
];

const EXPECTED = [
  { view: 'home', stat: 0 },
  { view: 'features', stat: 9 },
  { view: 'privacy', stat: 0 },
  { view: 'download', stat: 16.1 },
];

const failures = [];
function check(condition, message) {
  if (!condition) failures.push(message);
  console.log(`${condition ? 'ok  ' : 'FAIL'}  ${message}`);
}

const { server, port } = await serve();
await mkdir(shots, { recursive: true });

const browser = await chromium.launch();
const base = `http://127.0.0.1:${port}/`;

for (const vp of VIEWPORTS) {
  const context = await browser.newContext({
    viewport: { width: vp.width, height: vp.height },
    deviceScaleFactor: 1,
  });
  const page = await context.newPage();
  const consoleErrors = [];
  page.on('console', (msg) => {
    if (msg.type() === 'error') consoleErrors.push(msg.text());
  });
  page.on('pageerror', (err) => consoleErrors.push(String(err)));

  await page.goto(base, { waitUntil: 'networkidle' });
  await page.waitForTimeout(2200); // let the counters land

  // One viewport: nothing may scroll.
  const overflow = await page.evaluate(() => ({
    x: document.documentElement.scrollWidth - document.documentElement.clientWidth,
    y: document.documentElement.scrollHeight - document.documentElement.clientHeight,
  }));
  check(overflow.x <= 0, `${vp.name}: no horizontal overflow (${overflow.x}px)`);
  check(overflow.y <= 1, `${vp.name}: no vertical overflow (${overflow.y}px)`);
  check(consoleErrors.length === 0, `${vp.name}: no console errors (${consoleErrors.join(' | ')})`);

  // The readout landed on its real numbers.
  const values = await page.$$eval('.stat__value', (nodes) =>
    nodes.map((n) => Number(n.textContent)),
  );
  const expected = [9, 0, 16.1, 3.4];
  check(
    JSON.stringify(values) === JSON.stringify(expected),
    `${vp.name}: readout reads ${JSON.stringify(values)} (expected ${JSON.stringify(expected)})`,
  );

  // The headline is present, visible and made of two lines.
  const headline = await page.evaluate(() => {
    const lines = Array.from(document.querySelectorAll('.headline__line'));
    return {
      count: lines.length,
      visible: lines.every((l) => l.getBoundingClientRect().height > 0),
      text: lines.map((l) => l.textContent.trim()),
    };
  });
  check(headline.count === 2 && headline.visible, `${vp.name}: headline shows two lines`);
  check(
    headline.text.join(' ').length <= 40,
    `${vp.name}: headline is short (${headline.text.join(' ').length} chars)`,
  );

  await page.screenshot({ path: join(shots, `${vp.name}-home.png`) });

  // axe
  const results = await new AxeBuilder({ page })
    .withTags(['wcag2a', 'wcag2aa', 'wcag21a', 'wcag21aa'])
    .analyze();
  check(
    results.violations.length === 0,
    `${vp.name}: axe clean (${results.violations.map((v) => `${v.id}: ${v.nodes.length}`).join(', ')})`,
  );

  // The other views.
  if (vp.name === 'desktop' || vp.name === 'phone') {
    for (const step of EXPECTED.slice(1)) {
      await page.click(`.navpill__link[data-view="${step.view}"]`).catch(async () => {
        await page.click(`.burger`);
        await page.click(`.sheet__link[data-view="${step.view}"]`);
      });
      await page.waitForTimeout(700);
      const shown = await page.$eval(`#view-${step.view}`, (el) => !el.hidden);
      check(shown, `${vp.name}: ${step.view} view shows after switching`);
      await page.screenshot({ path: join(shots, `${vp.name}-${step.view}.png`) });
    }
  }

  await context.close();
}

await browser.close();
server.close();

console.log('');
if (failures.length) {
  console.error(`${failures.length} check(s) failed:`);
  failures.forEach((f) => console.error(`  - ${f}`));
  process.exit(1);
}
console.log(`all checks passed — screenshots in ${shots}`);
