// The steps beyond reading, clicking and writing: looking one thing up, pointing, ticking, choosing a file.
import {
  IN_A_FRAME,
  contains,
  fail,
  fieldIn,
  FRAME,
  judged,
  lockTargets,
  reach,
  target,
  usable,
} from "./act";
import { activeOf, attr, every, fits, hitAt, up } from "./dom";
import { P, S } from "./page";

/** What a click at a point of the view would do there, for a canvas or a map that has nothing to name. */
P.prepareAt = ({ x, y }) => {
  S.acted = true;
  const hit = x >= 0 && y >= 0 && x < innerWidth && y < innerHeight ? hitAt(document, x, y) : null;
  if (!hit) return fail("That point isn't on the page's view.");
  if (fits(hit, FRAME)) return fail(IN_A_FRAME);
  return judged(hit, { hit, x, y });
};

/** Where an element is, brought into view, for the pointer to rest on it. */
P.point = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  const at = reach(found.el);
  if (!at.ok) return at;
  return {
    ok: true,
    x: at.x,
    y: at.y,
    name: P.describe(found.el),
    targets: lockTargets([found.el], "click"),
  };
};

const TICKS = "input[type=checkbox],input[type=radio]";
const ROLES =
  "[role=checkbox],[role=radio],[role=switch],[role=menuitemcheckbox],[role=menuitemradio]";
const ticked = (el): boolean | null => {
  if (fits(el, TICKS)) return el.checked;
  const said = attr(el, "aria-checked") ?? attr(el, "aria-pressed");
  return said === null ? null : said === "true";
};

/** Whether a box is ticked, and whether a click can take its tick out. */
P.tick = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  const box = found.el.control ?? found.el.querySelector(`${TICKS},${ROLES}`) ?? found.el;
  const state = ticked(box) ?? ticked(found.el);
  if (state === null) return fail(`${P.describe(found.el)} isn't a box to tick.`);
  return {
    ok: true,
    name: P.describe(found.el),
    ticked: state,
    stays: fits(box, "input[type=radio],[role=radio],[role=menuitemradio]"),
  };
};

P.focus = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  const stopped = usable(found.el);
  if (stopped) return stopped;
  const el = fieldIn(found.el);
  el.focus();
  return contains(el, activeOf(el.ownerDocument))
    ? { ok: true, name: P.describe(el) }
    : fail(`${P.describe(el)} didn't take the focus.`);
};

P.selectAll = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  const el = fieldIn(found.el);
  const secret = P.secret(el);
  if (secret) return fail(`This is a ${secret} field. The person fills it in themselves.`);
  const stopped = usable(el);
  if (stopped) return stopped;
  if (!P.editable(el)) return fail(`${P.describe(el)} isn't a field to write in.`);
  el.focus();
  if (typeof el.select === "function") el.select();
  else el.ownerDocument.defaultView.getSelection().selectAllChildren(el);
  return { ok: true, name: P.describe(el) };
};

P.reveal = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  found.el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
  return { ok: true, name: P.describe(found.el), box: boxOf(found.el) };
};

/** Draws a frame around an element for a few seconds. */
P.highlight = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  found.el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
  const doc = found.el.ownerDocument;
  doc.getElementById("misty-agent-highlight")?.remove();
  const at = found.el.getBoundingClientRect();
  const frame = doc.createElement("div");
  frame.id = "misty-agent-highlight";
  frame.setAttribute("aria-hidden", "true");
  // The mark of what Misty draws, which doesn't count as the page reacting.
  frame.setAttribute("data-misty-agent-cursor", "");
  frame.style.cssText = `position:fixed;left:${at.left - 4}px;top:${at.top - 4}px;width:${at.width + 8}px;height:${at.height + 8}px;box-sizing:border-box;border:2px solid #3b82f6;border-radius:6px;box-shadow:0 0 0 4px rgb(59 130 246 / 25%);pointer-events:none;z-index:2147483646`;
  doc.documentElement.append(frame);
  setTimeout(() => frame.remove(), 5000);
  return { ok: true, name: P.describe(found.el) };
};

/** Writes the refs of a fresh snapshot on the controls that are in view, for a picture, or takes them off again. */
P.labels = ({ shown }) => {
  document.getElementById("misty-agent-labels")?.remove();
  if (!shown) return { ok: true };
  const sheet = document.createElement("div");
  sheet.id = "misty-agent-labels";
  sheet.setAttribute("aria-hidden", "true");
  sheet.setAttribute("data-misty-agent-cursor", "");
  sheet.style.cssText = "position:fixed;inset:0;pointer-events:none;z-index:2147483646";
  for (const { ref } of P.build(document, { maxRefs: 300 }).interactive) {
    const el = S.refs.get(ref)?.el;
    if (!el || el.ownerDocument !== document || !visible(el)) continue;
    const at = el.getBoundingClientRect();
    if (at.bottom < 0 || at.right < 0 || at.top > innerHeight || at.left > innerWidth) continue;
    const frame = document.createElement("div");
    frame.style.cssText = `position:absolute;left:${at.left}px;top:${at.top}px;width:${at.width}px;height:${at.height}px;box-sizing:border-box;outline:1px solid #e11d48`;
    const name = document.createElement("span");
    name.textContent = ref;
    name.style.cssText = `position:absolute;left:0;top:${at.top < 14 ? 0 : -13}px;font:600 11px/13px ui-monospace,monospace;color:#fff;background:#e11d48;padding:0 3px;border-radius:2px;white-space:nowrap`;
    frame.append(name);
    sheet.append(frame);
  }
  document.documentElement.append(sheet);
  return { ok: true };
};

const boxOf = (el) => {
  const box = el.getBoundingClientRect();
  const [x, y, width, height] = [box.left, box.top, box.width, box.height].map(Math.round);
  return { x, y, width, height };
};
const MOST = 20_000;
const cut = (text: string) => ({ value: text.slice(0, MOST), truncated: text.length > MOST });
const STYLES = [
  "display",
  "position",
  "color",
  "background-color",
  "font-family",
  "font-size",
  "font-weight",
  "line-height",
  "margin",
  "padding",
  "border",
  "border-radius",
  "width",
  "height",
  "gap",
  "opacity",
  "z-index",
  "overflow",
  "visibility",
];

/** HTML without what a field holds that isn't on the screen: passwords, codes, cards and hidden values. */
const htmlOf = (el) => {
  const copy = el.cloneNode(true);
  const fieldsOf = (root) => [root, ...root.querySelectorAll("input,textarea")];
  const copies = fieldsOf(copy);
  // The real field is judged, since what names it may be outside the copy.
  fieldsOf(el).forEach((real, at) => {
    if (!fits(real, "input[type=hidden]") && !P.secret(real)) return;
    copies[at].removeAttribute("value");
    if (copies[at].tagName === "TEXTAREA") copies[at].textContent = "";
  });
  for (const script of copy.querySelectorAll(
    "script:not([src]),meta[name*=csrf i],meta[name*=token i]",
  ))
    script.remove();
  return copy.outerHTML;
};

/** One thing about what a selector names. */
P.get = (args) => {
  const { what, name } = args;
  if (what === "count") {
    try {
      return { ok: true, value: every(String(args.selector ?? "")).length };
    } catch {
      return fail("Counting takes a CSS selector.");
    }
  }
  const found = args.selector ? P.pick(args) : { ok: true, el: document.documentElement };
  if (!found.ok) return found;
  const el = found.el;
  if (what === "text") return { ok: true, ...cut(el.innerText ?? el.textContent ?? "") };
  if (what === "html") return { ok: true, ...cut(htmlOf(el)) };
  if (what === "box") return { ok: true, value: boxOf(el) };
  if (what === "styles") {
    const style = el.ownerDocument.defaultView.getComputedStyle(el);
    const wanted = name ? [String(name)] : STYLES;
    return {
      ok: true,
      value: Object.fromEntries(wanted.map((one) => [one, style.getPropertyValue(one)])),
    };
  }
  const secret = P.secret(el) || (fits(el, "input[type=hidden]") && "hidden");
  if (what === "value") {
    const field = fieldIn(el);
    const kept = P.secret(field) || (fits(field, "input[type=hidden]") && "hidden");
    if (kept) return fail(`This is a ${kept} field, so its value stays on the page.`);
    if (!("value" in field)) return fail(`${P.describe(el) || "That"} holds no value.`);
    return { ok: true, ...cut(String(field.value ?? "")) };
  }
  if (what === "attribute") {
    if (!name) return fail("Say which attribute with name.");
    if (secret && String(name).toLowerCase() === "value")
      return fail(`This is a ${secret} field, so its value stays on the page.`);
    const value = attr(el, String(name));
    return value === null ? { ok: true, value: null } : { ok: true, ...cut(value) };
  }
  return fail("Say what to get: text, html, value, attribute, count, box or styles.");
};

const visible = (el) => {
  const box = el.getBoundingClientRect();
  return box.width > 0 && box.height > 0 && !P.hidden(el);
};

P.is = (args) => {
  const found = target(args);
  if (!found.ok) return found;
  const el = found.el;
  const answers = {
    visible: () => visible(el),
    enabled: () => {
      for (let node = el; node; node = up(node))
        if (fits(node, ":disabled,[aria-disabled=true]")) return false;
      return true;
    },
    checked: () => ticked(el.control ?? el) === true,
    focused: () => contains(el, activeOf(el.ownerDocument)),
  };
  const answer = answers[args.state];
  return answer
    ? { ok: true, name: P.describe(el), value: answer() }
    : fail("Say which state: visible, enabled, checked or focused.");
};

/** Whether a page is where a step waits for it to be. What is missing isn't met, or is, when it should be gone. */
P.waitFor = ({ selector, documentId, text, gone }) => {
  const met: boolean[] = [];
  if (selector) {
    const found = P.pick({ selector, documentId });
    if (found.notASelector) return found;
    met.push((found.ok && visible(found.el)) !== !!gone);
  }
  if (text) {
    const words = (document.body?.innerText ?? "").replace(/\s+/g, " ").toLowerCase();
    met.push(words.includes(String(text).replace(/\s+/g, " ").trim().toLowerCase()) !== !!gone);
  }
  return { ok: true, met: met.every(Boolean) };
};

/** The same check as for writing, for text that goes where the cursor is. */
P.prepareInsert = () => {
  const found = P.prepareType({});
  if (!found.ok) return found;
  return P.editable(activeOf(document)) || activeOf(document)?.shadowRoot
    ? found
    : fail("The cursor isn't in a field. Click the field or use browser_focus first.");
};

/** The file field a step means. It stays in `chosen` for Misty to put the files in. */
P.prepareUpload = (args) => {
  const named = args.selector || args.label;
  const found = named ? target(args) : { ok: true, el: document.body };
  if (!found.ok) return found;
  const FILES = "input[type=file]";
  const near = (el) => {
    for (let node = el, depth = 0; node && depth < 5; node = up(node), depth++) {
      const fields = node.querySelectorAll(FILES);
      if (fields.length === 1) return fields[0];
      if (fields.length) return null;
    }
    return null;
  };
  const el = fits(found.el, FILES)
    ? found.el
    : fits(found.el.control ?? found.el, FILES)
      ? found.el.control
      : near(found.el);
  if (!el) return fail("No single file field is there. Name it with its ref or a CSS selector.");
  if (el.disabled) return fail("This file field is turned off on the page.");
  S.chosen = el;
  return {
    ok: true,
    name: P.describe(el) || P.describe(found.el) || "a file field",
    multiple: el.multiple,
    accept: attr(el, "accept") ?? "",
  };
};

/** What a page keeps in its own storage. Values are left out unless `values` says otherwise. */
P.storage = ({ op, area, name, text, values }) => {
  const store = area === "session" ? sessionStorage : localStorage;
  const size = (key) => (store.getItem(key) ?? "").length;
  if (op === "list")
    return {
      ok: true,
      entries: Object.keys(store)
        .slice(0, 200)
        .map((key) => ({
          name: key,
          size: size(key),
          ...(values ? { value: (store.getItem(key) ?? "").slice(0, 2000) } : {}),
        })),
    };
  if (op === "clear") {
    store.clear();
    return { ok: true };
  }
  if (!name) return fail("Say which entry with name.");
  if (op === "get") {
    const held = store.getItem(name);
    if (held === null) return fail("Nothing is stored under that name.");
    return values ? { ok: true, ...cut(held) } : { ok: true, size: held.length };
  }
  if (op === "set") {
    if (typeof text !== "string") return fail("Say what to store with text.");
    store.setItem(name, text);
    return { ok: true };
  }
  if (op === "delete") {
    store.removeItem(name);
    return { ok: true };
  }
  return fail("Say what to do with op: list, get, set, delete or clear.");
};
