// Finding what a step names, checking that a person could click it, and writing in a field.
import { activeOf, attr, every, fits, hitAt, up } from "./dom";
import { P, S } from "./page";

export const fail = (error: string): any => ({ ok: false, error });

export const contains = (el, node) => {
  for (let current = node; current; current = current.parentNode || current.host)
    if (current === el) return true;
  return false;
};
const receives = (el, hit) =>
  !!hit && (contains(el, hit) || contains(hit, el) || hit.closest("label")?.control === el);
const shows = (el) => {
  const box = el.getBoundingClientRect();
  return box.width > 0 && box.height > 0;
};

const textField = (el) =>
  el.tagName === "TEXTAREA" ||
  (el.tagName === "INPUT" &&
    ["text", "search", "email", "url", "tel", "number", "password", ""].includes(
      (attr(el, "type") || "text").toLowerCase(),
    ));
P.editable = (el) =>
  !!el && (el.isContentEditable || (textField(el) && !el.readOnly && !el.disabled));

/** What a step names: a ref from a snapshot, such as e12, or a CSS selector. */
P.pick = ({ selector, documentId }) => {
  const ref = /^(?:ref=)?(e\d{1,8})$/.exec(String(selector ?? "").trim());
  if (ref) return P.resolve(ref[1], documentId);
  let found: any[];
  try {
    found = every(selector);
  } catch {
    return { ...fail("That isn't a CSS selector or a ref from a snapshot."), notASelector: true };
  }
  const el = found.find(shows) ?? found[0];
  return el ? { ok: true, el } : fail("Nothing on the page matches that selector.");
};

/** The one control that a label names, by its whole name or a part of it. */
const named = (label: string) => {
  const wanted = label.trim().toLowerCase();
  const controls = P.build(document, { maxRefs: 2000 }).interactive.map((node) => ({
    name: node.name.toLowerCase(),
    el: S.refs.get(node.ref).el,
  }));
  const exact = controls.filter((one) => one.name === wanted);
  const found = exact.length
    ? exact
    : controls.filter((one) => wanted && one.name.includes(wanted));
  if (found.length === 1) return { ok: true, el: found[0].el };
  return fail(
    found.length
      ? `${found.length} controls on the page are called that. Name the one you mean with a ref from browser_snapshot.`
      : `Nothing on the page is called “${P.clip(label, 80)}”.`,
  );
};

/** What a click or typing names. A selector that is no selector is read as a label. */
export const target = (args) => {
  const selector = String(args.selector ?? "").trim();
  const label = String(args.label ?? "").trim();
  if (!selector) return named(label);
  const picked = P.pick(args);
  const isRef = /^(?:ref=)?e\d+$/.test(selector);
  return picked.ok || isRef
    ? picked
    : label
      ? named(label)
      : picked.notASelector
        ? named(selector)
        : picked;
};

export const usable = (el) => {
  if (P.hidden(el)) return fail(`${P.describe(el)} is hidden.`);
  for (let node = el; node; node = up(node))
    if (fits(node, ":disabled,[aria-disabled=true]"))
      return fail(`${P.describe(el)} is turned off on the page.`);
  return null;
};

export const FRAME = "iframe,frame,object,embed";
export const IN_A_FRAME =
  "That is a frame with a page of its own. Use a control inside it, by its ref from browser_snapshot.";

/** Places on an element to click, its middle first. */
const places = (box) => {
  const inset = (size) => Math.min(Math.max(2, size / 4), 8);
  const [x, y] = [box.left + box.width / 2, box.top + box.height / 2];
  return [
    [x, y],
    [box.left + inset(box.width), y],
    [box.right - inset(box.width), y],
    [x, box.top + inset(box.height)],
    [x, box.bottom - inset(box.height)],
  ];
};

/** A place in a frame as a place on the page around it, if that page shows the frame there. */
const outward = (frame, x: number, y: number): any => {
  const edge = frame.getBoundingClientRect();
  const style = frame.ownerDocument.defaultView.getComputedStyle(frame);
  const at = {
    x: edge.left + frame.clientLeft + (parseFloat(style.paddingLeft) || 0) + x,
    y: edge.top + frame.clientTop + (parseFloat(style.paddingTop) || 0) + y,
  };
  const over = hitAt(frame.ownerDocument, at.x, at.y);
  return over === frame ? { ok: true, ...at } : { ok: false, over };
};
/** The same through every frame of this site around `el`, out to the window. */
const onWindow = (el, x: number, y: number): any => {
  let at: any = { ok: true, x, y };
  for (const [frame] of P.frameChain(el).reverse()) {
    at = outward(frame, at.x, at.y);
    if (!at.ok) return at;
  }
  return at;
};

/** Where a point in another site's frame lies in the window (page/frames.rs finds the frame's element). */
P.framePoint = (frame, x: number, y: number) => {
  const top = frame.getBoundingClientRect().top + y;
  if (top < 0 || top > innerHeight)
    frame.ownerDocument.defaultView.scrollBy({ top: top - innerHeight / 2, behavior: "instant" });
  const at = outward(frame, x, y);
  return at.ok ? onWindow(frame, at.x, at.y) : { ok: false };
};

/** Brings an element into view and finds a point on it that gets the click, or says why none does. */
export const reach = (el): any => {
  const view = el.ownerDocument.defaultView;
  const outside = (box) =>
    box.top < 0 || box.left < 0 || box.bottom > view.innerHeight || box.right > view.innerWidth;
  if (outside(el.getBoundingClientRect()))
    el.scrollIntoView({ block: "center", inline: "center", behavior: "instant" });
  const box = el.getBoundingClientRect();
  if (box.width < 1 || box.height < 1) return fail(`${P.describe(el)} isn't visible on the page.`);
  let over = null;
  for (const [x, y] of places(box)) {
    if (x < 0 || y < 0 || x >= view.innerWidth || y >= view.innerHeight) continue;
    const hit = hitAt(el.ownerDocument, x, y);
    if (!receives(el, hit)) {
      over ??= hit;
      continue;
    }
    if (fits(hit, FRAME)) return fail(IN_A_FRAME);
    const at = onWindow(el, x, y);
    if (at.ok) return { ok: true, hit, x: at.x, y: at.y };
    over ??= at.over;
  }
  return fail(
    `${P.describe(el)} is covered by ${(over && P.describe(over)) || "something else"}. Close or scroll past it first.`,
  );
};

const word = (value) =>
  typeof value === "string" && value.trim() ? value.trim().slice(0, 300) : null;
const byId = (el, name) =>
  (attr(el, name) ?? "")
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => el.ownerDocument.getElementById(id)?.textContent ?? "")
    .join(" ");
/** What Misty's click lock for Bots judges (`ClickTarget` in misty-cef). */
const forLock = (el, action: string) => {
  // What a person wrote in a field says nothing of what the field is.
  const written = action !== "click" && P.editable(el);
  const inner = [...(el.shadowRoot?.children ?? [])]
    .map((part) => (/^(style|link|script)$/i.test(part.tagName) ? "" : (part.innerText ?? "")))
    .join(" ");
  const pictures = [...el.querySelectorAll("img[alt],svg title")]
    .slice(0, 5)
    .map((image) => image.getAttribute("alt") ?? image.textContent)
    .join(" ");
  const button = el.tagName === "INPUT" && /^(button|submit|reset|image)$/i.test(el.type);
  const form = el.form ?? el.closest("form");
  const link = el.closest("a[href],area[href]");
  return {
    action,
    tag: el.tagName.toLowerCase(),
    inputType: word(attr(el, "type")),
    role: word(attr(el, "role")),
    text: written
      ? ""
      : [
          el.innerText ?? el.textContent ?? "",
          inner,
          button ? el.value : "",
          pictures,
          attr(el, "alt") ?? "",
        ]
          .join(" ")
          .replace(/\s+/g, " ")
          .trim()
          .slice(0, 2000),
    ariaLabel: word(`${attr(el, "aria-label") ?? ""} ${byId(el, "aria-labelledby")}`),
    title: word(attr(el, "title")),
    name: word(attr(el, "name")),
    id: word(attr(el, "id")),
    placeholder: word(attr(el, "placeholder")),
    autocomplete: word(attr(el, "autocomplete")),
    href: link ? String(link.href?.baseVal ?? link.href) : null,
    formAction: form ? P.formAddress(form, el) || location.href : null,
    insideForm: !!form,
    isFormSubmit: !!form && (el.type === "submit" || el.type === "image"),
    hasElementIdentity: true,
  };
};
export const lockTargets = (reached, action: string) => {
  const found = new Set<any>(reached);
  for (const el of reached)
    for (let root = el.getRootNode(); root instanceof ShadowRoot; root = root.host.getRootNode())
      found.add(root.host);
  return [...found].map((el) => forLock(el, action));
};

/** Everything that decides whether an element may be clicked, and where. Nothing is clicked here. */
P.prepareClick = (args) => {
  S.acted = true;
  const found = target(args);
  if (!found.ok) return found;
  const el = found.el;
  const stopped = usable(el);
  if (stopped) return stopped;
  if (fits(el, FRAME)) return fail(IN_A_FRAME);
  if (fits(el, "select"))
    return fail("Choose from this list with browser_type, with the option as its text.");
  const point = reach(el);
  if (!point.ok) return point;
  return judged(el, point);
};

/** What a click at a point would do to an element there. */
export const judged = (el, point): any => {
  const reached = P.reached(el, point.hit);
  if (reached.some((each) => fits(each, "input[type=file]")))
    return fail("Choose a file on a website with browser_upload.");
  return {
    ok: true,
    x: point.x,
    y: point.y,
    name: P.describe(el),
    ...P.judgeClick(el, point.hit),
    targets: lockTargets(reached, "click"),
  };
};

/** The real field in a box that wraps one, such as a list you can type in. */
export const fieldIn = (el) =>
  P.editable(el) || el.tagName === "SELECT" || el.tagName === "INPUT"
    ? el
    : (el.querySelector(
        'input:not([type=hidden]),textarea,[contenteditable=""],[contenteditable=true]',
      ) ?? el);

/** What typing writes in, or what a key goes to. A key that names nothing goes to what has the focus. */
const typed = (args) => {
  if (args.selector || args.label) {
    const found = target(args);
    return found.ok ? { ok: true, el: fieldIn(found.el) } : found;
  }
  const el = activeOf(document) ?? document.body;
  return fits(el, FRAME) ? fail(IN_A_FRAME) : { ok: true, el };
};

/** Everything that decides whether an agent may write in a field, or press a key in it. */
P.prepareType = (args) => {
  S.acted = true;
  const found = typed(args);
  if (!found.ok) return found;
  const el = found.el;
  const secret = P.secret(el);
  if (secret) return fail(`This is a ${secret} field. The person fills it in themselves.`);
  if (el !== document.body) {
    const stopped = usable(el);
    if (stopped) return stopped;
  }
  const label = el.labels?.[0]?.textContent ?? "";
  const called = ["name", "id", "placeholder", "aria-label", "title", "autocomplete"].map(
    (name) => attr(el, name) ?? "",
  );
  const targets = lockTargets([el], args.key ? "keyPress" : "typeText");
  // Enter in a field sends its form, which is what the lock stops Bots from.
  if (args.key === "Enter" && el.tagName !== "TEXTAREA" && targets[0].insideForm)
    targets[0].isFormSubmit = true;
  return {
    ok: true,
    name: P.describe(el) || "the page",
    called: [...called, label, P.name(el)].filter(Boolean),
    ...P.judgeKey(el, args.key ?? ""),
    targets,
  };
};

/** Writes in the field that was looked at, or puts the focus in it for a key, if it is still the same. */
P.write = (args) => {
  const now = P.prepareType(args);
  if (!now.ok) return now;
  if (now.seal !== args.seal) return fail("The page changed before the typing. Look at it again.");
  const el = typed(args).el;
  if (typeof args.text === "string") return fill(el, args.text);
  if (el !== document.body && !contains(el, activeOf(document))) el.focus();
  const active = activeOf(el.ownerDocument);
  return el === document.body || contains(el, active)
    ? { ok: true }
    : fail(`${P.describe(el)} didn't take the focus.`);
};

const choose = (el, text: string) => {
  const view = el.ownerDocument.defaultView;
  const options: HTMLOptionElement[] = [...el.options];
  const open = options.filter((option) => !option.disabled);
  const option =
    open.find((one) => one.value === text || one.text.trim() === text) ??
    open.find((one) => one.text.trim().toLowerCase() === text.trim().toLowerCase());
  if (!option)
    return fail(
      `The list has no such option. It has: ${options
        .slice(0, 20)
        .map((one) => one.text.trim())
        .join(", ")}.`,
    );
  el.focus();
  el.value = option.value;
  option.selected = true;
  el.dispatchEvent(new view.Event("input", { bubbles: true }));
  el.dispatchEvent(new view.Event("change", { bubbles: true }));
  return { ok: true, value: option.text.trim() };
};

const fill = (el, text: string) => {
  const view = el.ownerDocument.defaultView;
  const doc = el.ownerDocument;
  if (el.tagName === "SELECT") return choose(el, text);
  const isText = textField(el);
  if (
    el.tagName === "INPUT" &&
    !isText &&
    /^(checkbox|radio|button|submit|reset|image|file|hidden)$/i.test(el.type)
  )
    return fail(`${P.describe(el)} isn't a field to write in. Click it instead.`);
  if (el.readOnly || el.disabled) return fail(`${P.describe(el)} can't be changed.`);
  if (el.tagName === "INPUT" || isText) {
    el.focus();
    if (isText) {
      el.select();
      // This way the page gets the events a person's typing gives.
      doc.execCommand(text ? "insertText" : "delete", false, text);
    }
    if (el.value !== text) {
      const kind = el.tagName === "INPUT" ? view.HTMLInputElement : view.HTMLTextAreaElement;
      Object.getOwnPropertyDescriptor(kind.prototype, "value")!.set!.call(el, text);
      el.dispatchEvent(
        new view.InputEvent("input", { bubbles: true, inputType: "insertText", data: text }),
      );
      el.dispatchEvent(new view.Event("change", { bubbles: true }));
    }
    return { ok: true, value: P.clip(el.value, 200) };
  }
  if (!el.isContentEditable) return fail(`${P.describe(el) || "That"} isn't a field to write in.`);
  el.focus();
  const selection = view.getSelection();
  const all = doc.createRange();
  all.selectNodeContents(el);
  selection.removeAllRanges();
  selection.addRange(all);
  if (!doc.execCommand(text ? "insertText" : "delete", false, text))
    return fail("The website didn't take the text.");
  return { ok: true, value: P.clip(el.innerText ?? el.textContent ?? "", 200) };
};
