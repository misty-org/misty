// Serves Misty's desktop app and opens it in a browser without a window.
import { mkdtemp, rm } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { chromium } from "@playwright/test";
import { build, createServer, preview } from "vite";

const port = Number(process.env.MISTY_SPEED_PORT ?? 5199);
const config = { configFile: ".config/vite.config.ts", mode: "desktop", logLevel: "error" };
const pagePath = "src/tests/speed/page.html";

/** The way `npm run dev` does. */
async function serveSource() {
  process.env.MISTY_DESKTOP_DEV_PORT = String(port);
  // Without this a file saved meanwhile would reload the page.
  process.env.MISTY_DEV_FROZEN = "1";
  const server = await createServer(config);
  await server.listen();
  return () => server.close();
}

/** The way a release does, from a build that is thrown away afterwards. */
async function serveBuild() {
  const outDir = await mkdtemp(join(tmpdir(), "misty-speed-"));
  const remove = () => rm(outDir, { recursive: true, force: true });
  try {
    const input = join("desktop", pagePath);
    await build({ ...config, build: { outDir, rollupOptions: { input } } });
    const server = await preview({
      ...config,
      build: { outDir },
      preview: { host: "127.0.0.1", port, strictPort: true },
    });
    return async () => {
      await server.close();
      await remove();
    };
  } catch (error) {
    await remove();
    throw error;
  }
}

/**
 * Opens the app with one account signed in, in its development build unless `production`. Run it from the repo's root,
 * which the Vite config counts on. It ends with `close`, which stops the browser and the server.
 */
export async function openApp({ production = false } = {}) {
  const stop = await (production ? serveBuild() : serveSource());
  const browser = await chromium.launch();
  const close = async () => {
    await browser.close();
    await stop();
  };
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    watchLoads(page);
    // The first visits only find out which packages to prepare, and a frozen server never reloads for them. What was
    // asked for before they were ready is refused, here or in a page that the app loads ahead of need.
    for (let visit = 1, refused = true; refused; visit++) {
      if (visit === 9) throw new Error("The packages were never ready.");
      refused = false;
      const look = (response) => (refused ||= response.status() === 504);
      page.on("response", look);
      await page.goto(`http://127.0.0.1:${port}/${pagePath}`);
      await rest(page);
      page.off("response", look);
    }
    await page.waitForSelector("[data-workspace-pane]");
    return { page, close };
  } catch (error) {
    await close();
    throw error;
  }
}

/** What each page still waits for, and since when it waits for nothing. */
const loads = new WeakMap();

function watchLoads(page) {
  const load = { waiting: new Set(), since: Date.now() };
  loads.set(page, load);
  const done = (request) => {
    load.waiting.delete(request);
    load.since = Date.now();
  };
  page.on("request", (request) => load.waiting.add(request));
  page.on("requestfinished", done);
  page.on("requestfailed", done);
}

/**
 * Waits until the page has loaded and drawn nothing for a while. The app loads its other pages ahead of need, for
 * many seconds after a cold start, and what it draws meanwhile would count for the test.
 */
export async function rest(page, quiet = 2000) {
  const load = loads.get(page);
  for (const end = Date.now() + 120_000; Date.now() < end; await page.waitForTimeout(100)) {
    if (load.waiting.size || Date.now() - load.since < quiet) continue;
    if ((await page.evaluate(() => window.speed?.sinceDrawn() ?? Infinity)) >= quiet) return;
  }
  const waits = [...load.waiting].map((request) => request.url());
  throw new Error(`The page never came to rest. It waits for ${waits.join(", ") || "nothing"}.`);
}

/** Where the app is opened, with something that is in sight once it has. */
export const chat = (name) => ({
  route: `/build?thread=bthr_${name}`,
  shows: `[data-chat-row-key*="run_bthr_${name}_"]`,
});
export const bot = { route: "/bots?bot=bot_scout", shows: 'textarea[placeholder="Message Scout"]' };
export const social = {
  route: "/spaces/space-1/social/misty",
  shows: 'textarea[placeholder="Message #general"]',
};

/** Shows a place, in a tab of its own when asked, and lets the app come to rest. */
export async function show(page, place, newTab = false) {
  await page.evaluate(([route, tab]) => window.speed.open(route, tab), [place.route, newTab]);
  await page.waitForSelector(`${place.shows} >> visible=true`);
  await rest(page);
}

/** The message box of what is shown. */
export const composer = (page) =>
  page.locator('textarea[data-slot="textarea"]').and(page.locator(":visible")).last();
