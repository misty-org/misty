// Serves Misty's desktop app the way `npm run dev` does and opens it in a browser without a window.
import { chromium } from "@playwright/test";
import { createServer } from "vite";

const port = 5199;

/**
 * Opens the app with one account signed in. Run it from the repo's root, which the Vite config counts on.
 * It ends with `close`, which stops the browser and the server.
 */
export async function openApp() {
  process.env.MISTY_DESKTOP_DEV_PORT = String(port);
  // Without this a file saved meanwhile would reload the page.
  process.env.MISTY_DEV_FROZEN = "1";
  const server = await createServer({
    configFile: ".config/vite.config.ts",
    mode: "desktop",
    logLevel: "error",
  });
  await server.listen();
  const browser = await chromium.launch();
  const close = async () => {
    await browser.close();
    await server.close();
  };
  try {
    const page = await browser.newPage({ viewport: { width: 1440, height: 900 } });
    // The first visits only find out which packages to prepare, and a frozen server never reloads for them.
    for (let visit = 1; ; visit++) {
      await page.goto(`http://127.0.0.1:${port}/src/tests/speed/page.html`);
      try {
        await page.waitForSelector("[data-workspace-pane]", { timeout: 30_000 });
        break;
      } catch (error) {
        if (visit === 5) throw error;
      }
    }
    return { page, close };
  } catch (error) {
    await close();
    throw error;
  }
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
  await page.waitForTimeout(1500);
}

/** The message box of what is shown. */
export const composer = (page) =>
  page.locator('textarea[data-slot="textarea"]').and(page.locator(":visible")).last();
