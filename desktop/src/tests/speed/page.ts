// Opens the real app in an ordinary browser page, with a stand-in for its native side, and measures it.
import {
  sinceDrawn,
  startCounting,
  stopCounting,
  timeClick,
  timeKeys,
  type KeyTime,
} from "./probe";
import { installNative, unanswered } from "./native";
import { account } from "./world";

installNative();
const { deploymentStorageKey } = await import("@api/deployment/api");
localStorage.setItem(deploymentStorageKey("misty:account-sessions"), JSON.stringify([account]));
localStorage.setItem(deploymentStorageKey("misty:active-account-id"), account.id);
localStorage.setItem("misty.device:first-run-setup", JSON.stringify({ welcomed: true }));

const { requestOpenRoute } = await import("@shared/lib/openRoute");
const { startTurn } = await import("./stream");
let keys: { stop(): KeyTime[] } | undefined;
let turn: { stop(): Promise<void> } | undefined;
let click: Promise<number> | undefined;

/** A field that no component draws, to show what the page itself costs. */
function addPlainField() {
  const field = document.createElement("textarea");
  field.id = "plain-field";
  field.style.cssText = "position: fixed; inset: auto 0 0 auto; z-index: 9999";
  document.querySelector("[data-slot=app-workspace-shell]")!.append(field);
}

/** What the tests and the benchmark ask of the page. */
const speed = {
  open: requestOpenRoute,
  addPlainField,
  unanswered: () => [...unanswered],
  sinceDrawn,
  startCounting,
  stopCounting,
  startKeys: () => void (keys = timeKeys()),
  stopKeys: () => keys?.stop() ?? [],
  startClick: (selector: string) => void (click = timeClick(selector)),
  clickTime: () => click,
  startTurn: async (chat: string) => void (turn = await startTurn(chat)),
  stopTurn: () => turn?.stop(),
};
declare global {
  interface Window {
    speed: typeof speed;
  }
}
window.speed = speed;
await import("@/main");
