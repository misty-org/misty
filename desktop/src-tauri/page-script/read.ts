// Whether a page has loaded, settled or moved on, and the banners and popups that cover it.
import { activeOf, attr, every, fits, hitAt, up } from "./dom";
import { P, S } from "./page";

/** Marks this document before it is left, so the next one can be told from it. */
P.mark = ({ token }) => {
  S.mark = token;
  return { ok: true };
};

// A site's bot check, which a normal browser passes by waiting a few seconds. Never solved.
const CHALLENGE =
  /performing security verification|checking your browser|checking if the site connection is secure|verify(ing)? you are (a )?human|press (&|and) hold/;

/** How far the page is, and whether it shows what a selector names. */
P.waitCheck = ({ selector }) => {
  const text = (document.body?.innerText ?? document.body?.textContent ?? "").toLowerCase();
  const box = selector ? P.pick({ selector }) : null;
  if (box?.notASelector) return box;
  const size = box?.el?.getBoundingClientRect();
  return {
    ok: true,
    url: location.href,
    mark: S.mark,
    ready: document.readyState !== "loading",
    complete: document.readyState === "complete",
    challenge:
      /^just a moment/i.test(document.title || "") || (text.length < 3000 && CHALLENGE.test(text)),
    shows: !!size && size.width > 0 && size.height > 0,
  };
};

/** Scrolls the page, or the largest box in it that scrolls when the page itself doesn't. */
P.scroll = async ({ deltaY }) => {
  const page = document.scrollingElement ?? document.documentElement;
  let target: any = page;
  if (page.scrollHeight <= innerHeight + 4) {
    const boxes = every("*")
      .slice(0, 5000)
      .filter(
        (el) =>
          el.scrollHeight > el.clientHeight + 4 &&
          /auto|scroll|overlay/.test(getComputedStyle(el).overflowY),
      );
    const size = (el) => el.clientWidth * el.clientHeight;
    target = boxes.reduce(
      (most, el) => (most === page || size(el) > size(most) ? el : most),
      target,
    );
  }
  const before = target.scrollTop;
  target.scrollBy({ top: deltaY, behavior: "instant" });
  await pause(300);
  const tall = target === page ? innerHeight : target.clientHeight;
  return {
    ok: true,
    scrolled: Math.round(target.scrollTop - before),
    atStart: target.scrollTop <= 1,
    atEnd: target.scrollTop + tall >= target.scrollHeight - 2,
  };
};

// Misty's own cursor and ring on the page aren't the page reacting.
const own = (node) =>
  node?.nodeType === 1 &&
  (node.hasAttribute("data-misty-agent-cursor") || node.id === "misty-agent-ring");

/**
 * Whether a batch of mutation records is the page reacting. `styled` remembers, per element,
 * when its style last changed: an animation that rewrites a style every frame counts once, a
 * menu shown by `style.display` counts.
 */
const pageReacted = (records, styled) => {
  const now = performance.now();
  let real = false;
  for (const record of records) {
    if (
      own(record.target) ||
      [...record.addedNodes].some(own) ||
      [...record.removedNodes].some(own)
    )
      continue;
    if (record.type === "attributes") {
      // Writing an attribute's current value changes nothing (some apps rewrite a class every frame).
      if (
        record.oldValue ===
        record.target.getAttributeNS(record.attributeNamespace, record.attributeName)
      )
        continue;
      if (record.attributeName === "style") {
        const last = styled.get(record.target) ?? -1e9;
        styled.set(record.target, now);
        if (now - last <= 200) continue;
      }
    }
    real = true;
  }
  return real;
};

/** Resolves once the page has loaded and changed nothing for quietMs, or after maxMs. */
P.settle = ({ quietMs = 200, maxMs = 1500 }) =>
  new Promise((resolve) => {
    const styled = new WeakMap();
    const started = Date.now();
    let last = started;
    const observer = new MutationObserver((records) => {
      if (pageReacted(records, styled)) last = Date.now();
    });
    observer.observe(document, {
      subtree: true,
      childList: true,
      attributes: true,
      attributeOldValue: true,
      characterData: true,
    });
    const timer = setInterval(() => {
      const quiet = document.readyState !== "loading" && Date.now() - last >= quietMs;
      if (!quiet && Date.now() - started < maxMs) return;
      clearInterval(timer);
      observer.disconnect();
      resolve({ ok: true });
    }, 50);
  });

// What covers a page before anything was done on it. An agent's own tabs answer a cookie banner the most
// private way (reject, or only what is necessary), close a popup by its own close button, and hide what
// offers neither. Nothing is ever accepted, joined or agreed to.
const DECLINE =
  /^(reject|decline|deny|refuse)( all)?( cookies)?$|^(use |allow )?(only )?(strictly )?(necessary|essential|required)( cookies)?( only)?$|^only (necessary|essential|required)( cookies)?$|^reject (all )?(non-essential|optional|additional)( cookies)?$|^continue without (accepting|agreeing)$|^(don't|do not) accept$/i;
const CLOSE =
  /^(close|dismiss|no,? thanks|not now|maybe later|skip|×|✕|x)( (banner|notice|dialog|cookie (banner|notice)))?$/i;
const ACCEPT = /accept|agree|allow|got it|^ok$|understand/i;
const NOT_CLOSE =
  /sign ?up|subscribe|join|register|log ?in|sign ?in|accept|agree|allow|claim|get |yes|continue(?! without)|submit|buy|shop/i;
const CONTROLS =
  'button,[role=button],a[href="#"],a:not([href]),input[type=button],input[type=submit]';

const labelOf = (el) =>
  P.clip(
    (el.innerText ?? el.textContent) ||
      el.value ||
      el.getAttribute("aria-label") ||
      el.getAttribute("title") ||
      "",
    60,
  )
    .replace(/[.!]+$/, "")
    .trim();
const callsItself = (el) =>
  `${attr(el, "id") ?? ""} ${attr(el, "class") ?? ""} ${attr(el, "aria-label") ?? ""}`;
const hide = (box) => box.style.setProperty("display", "none", "important");
/** The dark layer behind a banner is often an element of its own, and stays when the banner goes. */
const hideEmptyCovers = () => {
  for (
    let tries = 0, cover = P.coveringPopup();
    cover?.empty && tries < 3;
    tries++, cover = P.coveringPopup()
  )
    hide(cover.box);
};

/** Buttons that show, also in web components, where some consent managers draw their banners. */
const shownControls = () => {
  const roots: any[] = [document];
  const found: any[] = [];
  for (let index = 0; index < roots.length && index < 50; index++) {
    const all = index ? [...roots[index].querySelectorAll("*")] : every("*");
    found.push(...all.filter((el) => fits(el, CONTROLS)));
    roots.push(...all.filter((el) => el.shadowRoot).map((el) => el.shadowRoot));
  }
  return found
    .map((el) => ({ el, label: labelOf(el) }))
    .filter(({ el, label }) => label && !P.hidden(el));
};

/** The cookie banner around a control. With `pinned`, only one that stays over the page counts. */
const consentBanner = (el, pinned = false) => {
  let about = false;
  for (let box = up(el), depth = 0; box && depth < 10; box = up(box), depth++) {
    about ||=
      /cookie|consent|privacy|gdpr|onetrust|didomi|cmp/i.test(callsItself(box)) ||
      /cookie|consent/i.test((box.textContent || "").slice(0, 2000));
    if (about && (!pinned || /fixed|sticky/.test(getComputedStyle(box).position))) return box;
  }
  return null;
};

P.declineConsent = () => {
  const controls = shownControls();
  const press = ({ el, label }) => {
    el.click();
    return { ok: true, done: label };
  };
  const decline = controls.find(({ el, label }) => DECLINE.test(label) && consentBanner(el));
  if (decline) return press(decline);
  const close = controls.find(({ el, label }) => CLOSE.test(label) && consentBanner(el, true));
  if (close) return press(close);
  const accept = controls.find(({ el, label }) => ACCEPT.test(label) && consentBanner(el, true));
  if (!accept) return { ok: true, done: "" };
  hide(consentBanner(accept.el, true));
  hideEmptyCovers();
  return { ok: true, done: "hidden" };
};

/** The box on top in the middle of the view: a dialog or a fixed layer over a quarter of it or more. */
P.coveringPopup = () => {
  for (const height of [0.5, 0.3, 0.7]) {
    let box: any = null;
    for (
      let el = hitAt(document, innerWidth / 2, innerHeight * height);
      el && el !== document.body && el !== document.documentElement;
      el = up(el)
    ) {
      if (
        !fits(el, "dialog[open],[role=dialog],[role=alertdialog],[aria-modal=true]") &&
        getComputedStyle(el).position !== "fixed"
      )
        continue;
      const size = el.getBoundingClientRect();
      if (size.width * size.height >= innerWidth * innerHeight * 0.25) box = el;
    }
    if (!box) continue;
    // Some sites draw the page itself in a fixed box. One with the main content or most of the text is the page.
    const [all, its] = [(document.body.innerText || "").length, (box.innerText || "").length];
    if (
      fits(box, "main,[role=main]") ||
      box.querySelector("main,[role=main]") ||
      (all > 400 && its > all * 0.6)
    )
      continue;
    if (!its && !box.querySelector(`${CONTROLS},input,select,textarea,img,video,iframe,canvas`))
      return { box, close: null, name: "", empty: true };
    const close = [
      ...box.querySelectorAll(`${CONTROLS},[aria-label],[class*=close i],[id*=close i]`),
    ].find((el) => {
      const label = labelOf(el);
      if (P.hidden(el) || NOT_CLOSE.test(label)) return false;
      return (
        CLOSE.test(label) ||
        /^(close|dismiss)\b/i.test(attr(el, "aria-label") || "") ||
        (/close|dismiss/i.test(callsItself(el)) && label.length <= 3)
      );
    });
    const heading = box.querySelector("h1,h2,h3,[role=heading]");
    return {
      box,
      close: close ?? null,
      name: P.clip(
        attr(box, "aria-label") || heading?.textContent || box.innerText || box.textContent,
        80,
      ),
    };
  }
  return null;
};

const pause = (ms) => new Promise((resolve) => setTimeout(resolve, ms));
/** Closes a popup nobody asked for, and checks that it went: its close button, then Escape, then hidden. */
P.dismissPopup = async () => {
  // A dialog that the agent's own click opened stays.
  const popup = S.acted ? null : P.coveringPopup();
  if (!popup) return { ok: true, done: "" };
  const gone = () =>
    !popup.box.isConnected || P.hidden(popup.box) || P.coveringPopup()?.box !== popup.box;
  if (popup.close) {
    popup.close.click();
    await pause(400);
    if (gone()) return { ok: true, done: "closed" };
  }
  if (!popup.empty) {
    for (const type of ["keydown", "keyup"])
      (activeOf(document) ?? document.body).dispatchEvent(
        new KeyboardEvent(type, { key: "Escape", code: "Escape", keyCode: 27, bubbles: true }),
      );
    await pause(300);
    if (gone()) return { ok: true, done: "closed" };
  }
  hide(popup.box);
  hideEmptyCovers();
  return { ok: true, done: "hidden" };
};
