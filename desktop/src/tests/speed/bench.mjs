// How fast the desktop app answers a letter, a tab and a page: `npm run bench:desktop` for the development build,
// `npm run bench:desktop -- production` for the one people get.
// It measures the page in Chromium with a stand-in for the native side, so the real app is a little different.
import { bot, chat, composer, openApp, show, social } from "./app.mjs";

const text = "the receipt still shows the old number and it should not";
const clicks = 12;
const rows = [];

const at = (sorted, part) => sorted[Math.min(sorted.length - 1, Math.floor(sorted.length * part))];

function report(what, times, target, more = {}) {
  const sorted = times.toSorted((a, b) => a - b);
  rows.push({
    what,
    "typical ms": Number(at(sorted, 0.5).toFixed(1)),
    "slowest 5% ms": Number(at(sorted, 0.95).toFixed(1)),
    "target ms": target,
    ...more,
  });
}

/** Types in a field, once for the time and once more for what each letter draws. */
async function typing(page, what, field) {
  await field.click();
  await page.evaluate(() => window.speed.startKeys());
  await page.keyboard.type(text, { delay: 70 });
  const times = await page.evaluate(() => window.speed.stopKeys());
  await page.evaluate(() => window.speed.startCounting());
  await page.keyboard.type("letters it", { delay: 60 });
  const { renders } = await page.evaluate(() => window.speed.stopCounting());
  const drawn = Object.values(renders).reduce((sum, count) => sum + count, 0);
  report(
    what,
    times.map((time) => time.shown),
    16,
    {
      "busy ms": Number(
        at(
          times.map((time) => time.work).toSorted((a, b) => a - b),
          0.5,
        ).toFixed(1),
      ),
      "renders per letter": Math.round(drawn / 10),
    },
  );
  await field.fill("");
}

/** Clicks between two things and times until the other one is in sight. */
async function switching(page, what, target, sides) {
  const times = [];
  for (let click = 0; click < clicks; click++) {
    const { button, shows } = sides[click % 2];
    await page.evaluate((selector) => window.speed.startClick(selector), shows);
    await button.click();
    times.push(await page.evaluate(() => window.speed.clickTime()));
    await page.waitForTimeout(500);
  }
  report(what, times, target);
}

const { page, close } = await openApp({ production: process.argv.includes("production") });
try {
  const first = chat("first");
  const second = chat("second");
  const tab = (name) =>
    page.getByRole("tab", { name, exact: true }).and(page.locator(":visible")).first();
  const rail = (name) => page.getByRole("button", { name, exact: true }).first();
  const chats = [
    { button: tab("Chat 2"), shows: second.shows },
    { button: tab("Chat 1"), shows: first.shows },
  ];

  await show(page, first);
  await page.evaluate(() => window.speed.addPlainField());
  await typing(page, "letter, a plain field", page.locator("#plain-field"));
  await typing(page, "letter, Build", composer(page));
  await show(page, second, true);
  await show(page, first);
  await switching(page, "tab, two long chats", 50, chats);
  await show(page, social);
  await typing(page, "letter, Social", composer(page));
  await switching(page, "page, Build and Social", 100, [
    { button: rail("Build"), shows: first.shows },
    { button: rail("Social"), shows: social.shows },
  ]);
  await show(page, bot, true);
  await typing(page, "letter, a Bot's chat", composer(page));

  await show(page, first);
  await page.evaluate(() => window.speed.startTurn("bthr_first"));
  await page.waitForTimeout(1500);
  await page.evaluate(() => window.speed.startCounting());
  await page.waitForTimeout(1000);
  const { commits, renders } = await page.evaluate(() => window.speed.stopCounting());
  await typing(page, "letter, Build, agent answering", composer(page));
  await switching(page, "tab, agent answering", 50, chats);
  await page.evaluate(() => window.speed.stopTurn());

  console.table(rows);
  console.log(
    `One second of an answer: ${commits} commits, ${renders.BuildThreadView ?? 0} renders of the whole chat page, ` +
      `${renders.AgentMessageView ?? 0} of messages.`,
  );
} finally {
  await close();
}
