// The script that reads an agent's page and checks what a step would do on it. Misty runs it beside the
// page, in a script world of its own (src/browser/agent_pages/page/world.rs), and asks it one thing at a
// time through `call`. `npm run build:page` bundles it.
import "./name";
import "./core";
import "./tree";
import "./consequence";
import "./total";
import "./act";
import "./read";
import "./sign_in";
import "./steps";
import { P } from "./page";

const OPERATIONS = [
  "snapshot",
  "find",
  "markdown",
  "part",
  "waitCheck",
  "settle",
  "scroll",
  "mark",
  "signIn",
  "declineConsent",
  "dismissPopup",
  "prepareClick",
  "prepareType",
  "write",
  "prepareAt",
  "point",
  "tick",
  "focus",
  "selectAll",
  "reveal",
  "highlight",
  "labels",
  "get",
  "is",
  "waitFor",
  "prepareInsert",
  "prepareUpload",
  "storage",
];

P.call = async (operation: string, args = {}) => {
  // What goes wrong is an answer that says no, so nothing is clicked on a page that couldn't be judged.
  try {
    return OPERATIONS.includes(operation)
      ? await P[operation](args)
      : { ok: false, error: "Unknown page operation." };
  } catch (error) {
    return {
      ok: false,
      error: `The page couldn't be read: ${String(error?.message ?? error).slice(0, 300)}`,
    };
  }
};
