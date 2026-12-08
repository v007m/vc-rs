import { expect, test, type Page } from '@playwright/test';

// Layout checks on the built site: the landing page's window cards and their titles, the header's
// search and tabs, and that no page scrolls sideways on a phone.
const BASE = '/vc-rs';
const DESKTOP = { width: 1440, height: 900 };
const PHONE = { width: 390, height: 844 };
const PAGES = [
  `${BASE}/`,
  `${BASE}/start/install/`,
  `${BASE}/start/quickstart/`,
  `${BASE}/start/concepts/`,
  `${BASE}/tutorial/`,
  `${BASE}/tutorial/meet-the-shop/`,
  `${BASE}/reference/cli/`,
  `${BASE}/guides/`,
];

for (const theme of ['dark', 'light']) {
  test.describe(`${theme} theme`, () => {
    test.beforeEach(async ({ page }) => {
      await page.addInitScript((t) => localStorage.setItem('starlight-theme', t), theme);
    });

    test('window cards side by side share one height and show whole lines', async ({ page }) => {
      await page.setViewportSize(DESKTOP);
      await page.goto(`${BASE}/`);
      const rows = page.locator('.lp-window-row');
      expect(await rows.count()).toBeGreaterThan(0);
      for (const row of await rows.all()) {
        const boxes = await row.locator('.lp-window').evaluateAll((els) =>
          els.map((e) => {
            const r = e.getBoundingClientRect();
            const pre = e.querySelector('pre');
            const clipped = pre ? pre.scrollWidth - pre.clientWidth : 0;
            return { top: Math.round(r.top), height: Math.round(r.height), clipped };
          }),
        );
        expect(boxes.length).toBe(3);
        const [first, second] = boxes;
        expect(second.top).toBe(first.top);
        expect(Math.abs(second.height - first.height)).toBeLessThanOrEqual(1);
        expect(boxes.map((b) => b.clipped)).toEqual([0, 0, 0]);
      }
    });

    for (const width of [360, 390]) {
      test(`window titles show whole at ${width}px, wrapping only after a slash`, async ({ page }) => {
        await page.setViewportSize({ width, height: 844 });
        await page.goto(`${BASE}/`);
        const titles = await page.locator('.lp-window-title').evaluateAll((els) =>
          els.map((e) => {
            const range = document.createRange();
            const lines = [...e.childNodes]
              .filter((n) => n.nodeType === Node.TEXT_NODE)
              .map((n) => (range.selectNodeContents(n), range.getClientRects().length));
            return { text: e.textContent ?? '', clipped: e.scrollWidth - e.clientWidth, lines };
          }),
        );
        expect(titles.map((t) => t.text)).toEqual(
          expect.arrayContaining(['services/users/users.api.yaml', 'Vibranium', 'Jest + supertest', 'When a check fails']),
        );
        for (const title of titles) {
          expect(title.clipped, title.text).toBeLessThanOrEqual(0);
          expect(title.lines.every((n) => n === 1), `${title.text}: ${title.lines}`).toBe(true);
        }
        const wrapped = titles.find((t) => t.text === 'services/users/crud.test.yaml');
        expect(wrapped?.lines.length, 'a path is cut after each slash').toBe(3);
      });
    }

    test('content scrolled under the header does not read through it', async ({ page }) => {
      await page.setViewportSize(DESKTOP);
      await page.goto(`${BASE}/`);
      await page.evaluate(() => window.scrollTo(0, 1800));
      const { background, blur } = await page.locator('header.header').evaluate((h) => {
        const style = getComputedStyle(h);
        return { background: style.backgroundColor, blur: style.backdropFilter };
      });
      expect(backgroundAlpha(background), background).toBeGreaterThanOrEqual(0.85);
      expect(blur).toContain('blur(');
    });

    for (const path of PAGES) {
      test(`no horizontal scroll at 390px: ${path}`, async ({ page }) => {
        await page.setViewportSize(PHONE);
        await page.goto(path);
        const [scroll, client] = await page.evaluate(() => [
          document.documentElement.scrollWidth,
          document.documentElement.clientWidth,
        ]);
        expect(scroll).toBeLessThanOrEqual(client);
      });
    }
  });
}

/** The alpha of a computed colour: `rgb(…)` is opaque, `rgba(… , a)` and `color(… / a)` carry it. */
function backgroundAlpha(color: string): number {
  const alpha = /(?:\/\s*|,\s*)([\d.]+)\)$/.exec(color);
  if (color.startsWith('rgb(') || !alpha) return color === 'transparent' ? 0 : 1;
  return Number(alpha[1]);
}

/** How far the search box's centre sits from the viewport's centre, in pixels. */
async function searchOffset(page: Page): Promise<number> {
  const box = await page.locator('.vc-search site-search button').first().boundingBox();
  expect(box).not.toBeNull();
  return Math.abs(box!.x + box!.width / 2 - DESKTOP.width / 2);
}

for (const path of [`${BASE}/`, `${BASE}/start/quickstart/`, `${BASE}/reference/cli/`]) {
  test(`search is centred in the header: ${path}`, async ({ page }) => {
    await page.setViewportSize(DESKTOP);
    await page.goto(path);
    expect(await searchOffset(page)).toBeLessThanOrEqual(2);
  });
}

test('landing tabs point at sections on the page', async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  await page.goto(`${BASE}/`);
  const hrefs = await page.locator('.vc-tabs a').evaluateAll((as) => as.map((a) => a.getAttribute('href') ?? ''));
  const anchors = hrefs.filter((h) => h.startsWith('#'));
  expect(anchors.length).toBeGreaterThan(0);
  for (const href of anchors) {
    await expect(page.locator(href), href).toHaveCount(1);
  }
  for (const href of hrefs.filter((h) => !h.startsWith('#'))) {
    expect((await page.request.get(href)).status(), href).toBe(200);
  }
});

test('docs area tabs resolve and mark the current area', async ({ page }) => {
  await page.setViewportSize(DESKTOP);
  await page.goto(`${BASE}/reference/cli/`);
  const tabs = page.locator('.vc-tabs[aria-label="Docs areas"] a');
  expect(await tabs.count()).toBeGreaterThan(0);
  for (const href of await tabs.evaluateAll((as) => as.map((a) => a.getAttribute('href') ?? ''))) {
    expect((await page.request.get(href)).status(), href).toBe(200);
  }
  await expect(page.locator('.vc-tabs a[aria-current]')).toHaveText('CLI');
});

test('the keyword index lists each key a page title names', async ({ page }) => {
  await page.goto(`${BASE}/reference/`);
  const terms = await page.locator('.ki-list code').allTextContents();
  for (const key of ['beforeAll', 'afterAll', 'afterResponse', 'call']) expect(terms, key).toContain(key);
});
