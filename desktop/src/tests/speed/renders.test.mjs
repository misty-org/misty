// What a letter, a tab and a streamed answer may draw. It counts and never times, so a busy machine can't fail it.
import assert from "node:assert/strict";
import { after, before, test } from "node:test";
import { bot, chat, composer, openApp, rest, show, social } from "./app.mjs";

const letters = "letters it";
const first = chat("first");
const second = chat("second");
let app;

before(async () => {
  app = await openApp();
});
after(() => app?.close());

/** What `act` and all that came of it drew, by component. */
async function drawn(act, settled = () => rest(app.page)) {
  await app.page.evaluate(() => window.speed.startCounting());
  await act();
  await settled();
  return (await app.page.evaluate(() => window.speed.stopCounting())).renders;
}

/** What ten letters draw in the message box in sight, after one that may change the page, such as its send button. */
async function typed() {
  const field = composer(app.page);
  await field.click();
  await field.press("a");
  await rest(app.page);
  const renders = await drawn(() => app.page.keyboard.type(letters, { delay: 60 }));
  await field.fill("");
  return renders;
}

test("a letter draws the message box of a Build chat and not the chat", async () => {
  await show(app.page, first);
  const renders = await typed();
  assert.ok(renders.BuildThreadComposer >= letters.length, "the letters were typed");
  assert.equal(renders.BuildThreadView ?? 0, 0);
  assert.equal(renders.AgentMessageView ?? 0, 0);
});

test("a letter draws the message box of a Bot's chat and no message", async () => {
  await show(app.page, bot, true);
  const renders = await typed();
  assert.ok(renders.ThreadComposer >= letters.length, "the letters were typed");
  assert.equal(renders.AgentMessageView ?? 0, 0);
});

test("a letter draws the message box of a channel once", async () => {
  await show(app.page, social, true);
  const renders = await typed();
  assert.equal(renders.SpaceChatComposer, letters.length);
});

test("going to another tab draws the two rows it changes and neither chat", async () => {
  await show(app.page, first);
  await show(app.page, second, true);
  await show(app.page, first);
  const tab = app.page.getByRole("tab", { name: "Chat 2", exact: true });
  const renders = await drawn(() => tab.and(app.page.locator(":visible")).first().click());
  assert.equal(renders.BuildThreadView ?? 0, 0);
  assert.equal(renders.BuildThreadRow, 2);
  assert.equal(renders.AgentMessageView ?? 0, 0);
});

test("a piece of an answer draws that answer and not the other messages", async () => {
  await show(app.page, first);
  await app.page.evaluate(() => window.speed.startTurn("bthr_first"));
  await app.page.waitForTimeout(1500);
  const seconds = 2;
  const renders = await drawn(
    () => undefined,
    () => app.page.waitForTimeout(seconds * 1000),
  );
  await app.page.evaluate(() => window.speed.stopTurn());
  assert.ok(renders.BuildThreadView > 0, "the answer was streaming");
  // Pieces come every 30 ms and are handed on together every 80 ms.
  assert.ok(
    renders.BuildThreadView <= seconds * 14,
    `${renders.BuildThreadView} renders of the chat`,
  );
  // The question and the answer of the turn that runs.
  assert.ok(
    renders.AgentMessageView <= renders.BuildThreadView * 2,
    `${renders.AgentMessageView} renders of messages for ${renders.BuildThreadView} of the chat`,
  );
});
