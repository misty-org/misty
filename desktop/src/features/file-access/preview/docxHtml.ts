const ALLOWED_DOCX_TAGS = new Set([
  "p",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "ul",
  "ol",
  "li",
  "table",
  "thead",
  "tbody",
  "tr",
  "th",
  "td",
  "strong",
  "em",
  "b",
  "i",
  "u",
  "s",
  "sub",
  "sup",
  "br",
  "hr",
  "blockquote",
  "pre",
  "code",
  "span",
  "div",
  "a",
  "img",
]);

const DROP_SUBTREE_TAGS = new Set([
  "script",
  "style",
  "iframe",
  "object",
  "embed",
  "link",
  "meta",
  "base",
  "template",
  "noscript",
  "svg",
  "math",
  "form",
  "input",
  "textarea",
  "button",
  "select",
  "option",
  "audio",
  "video",
  "source",
  "canvas",
  "applet",
]);

const SAFE_DATA_IMAGE_RE = /^data:image\/(?:png|jpeg|gif|webp);base64,[A-Za-z0-9+/=\s]+$/i;
const SAFE_SPAN_INT_RE = /^[1-9]\d{0,2}$/;

function safeAnchorHref(raw: string | null): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!/^(?:https?:|mailto:)/i.test(trimmed)) return null;
  try {
    const parsed = new URL(trimmed);
    if (
      parsed.protocol === "https:" ||
      parsed.protocol === "http:" ||
      parsed.protocol === "mailto:"
    ) {
      return parsed.href;
    }
  } catch {
    return null;
  }
  return null;
}

function sanitizeDocxNode(node: Node, outDoc: Document): Node | null {
  if (node.nodeType === Node.TEXT_NODE) {
    return outDoc.createTextNode(node.nodeValue ?? "");
  }
  if (node.nodeType !== Node.ELEMENT_NODE) return null;

  const el = node as Element;
  const tag = el.tagName.toLowerCase();
  if (DROP_SUBTREE_TAGS.has(tag)) return null;

  if (!ALLOWED_DOCX_TAGS.has(tag)) {
    const frag = outDoc.createDocumentFragment();
    for (const child of el.childNodes) {
      const cleanChild = sanitizeDocxNode(child, outDoc);
      if (cleanChild) frag.appendChild(cleanChild);
    }
    return frag;
  }

  if (tag === "img") {
    const src = (el.getAttribute("src") ?? "").trim();
    if (!SAFE_DATA_IMAGE_RE.test(src)) return null;
    const cleanImg = outDoc.createElement("img");
    cleanImg.setAttribute("src", src.replace(/\s+/g, ""));
    return cleanImg;
  }

  const cleanEl = outDoc.createElement(tag);
  if (tag === "td" || tag === "th") {
    const colspan = (el.getAttribute("colspan") ?? "").trim();
    const rowspan = (el.getAttribute("rowspan") ?? "").trim();
    if (SAFE_SPAN_INT_RE.test(colspan)) cleanEl.setAttribute("colspan", colspan);
    if (SAFE_SPAN_INT_RE.test(rowspan)) cleanEl.setAttribute("rowspan", rowspan);
  } else if (tag === "a") {
    const href = safeAnchorHref(el.getAttribute("href"));
    if (href) {
      cleanEl.setAttribute("href", href);
      cleanEl.setAttribute("target", "_blank");
      cleanEl.setAttribute("rel", "noopener noreferrer");
    }
  }

  for (const child of el.childNodes) {
    const cleanChild = sanitizeDocxNode(child, outDoc);
    if (cleanChild) cleanEl.appendChild(cleanChild);
  }
  return cleanEl;
}

/** A Word document's HTML with only plain content left in it. */
export function sanitizeDocxHtml(raw: string): string {
  const parser = new DOMParser();
  const parsed = parser.parseFromString(raw, "text/html");
  const outDoc = document.implementation.createHTMLDocument("");
  for (const child of parsed.body.childNodes) {
    const clean = sanitizeDocxNode(child, outDoc);
    if (clean) outDoc.body.appendChild(clean);
  }
  return outDoc.body.innerHTML;
}

/** The same HTML with each match marked and numbered, up to 500 of them. */
export function highlightDocxMatches(
  sanitizedHtml: string,
  rawQuery: string,
): { html: string; count: number } {
  const needle = rawQuery.trim().toLowerCase();
  if (!needle || !sanitizedHtml) return { html: sanitizedHtml, count: 0 };
  const parser = new DOMParser();
  const doc = parser.parseFromString(sanitizedHtml, "text/html");
  const walker = doc.createTreeWalker(doc.body, NodeFilter.SHOW_TEXT);
  const textNodes: globalThis.Text[] = [];
  let current: Node | null;
  while ((current = walker.nextNode())) {
    if (current.nodeValue) textNodes.push(current as globalThis.Text);
  }
  let matchIdx = 0;
  for (const textNode of textNodes) {
    if (matchIdx >= 500) break;
    const original = textNode.nodeValue ?? "";
    const lower = original.toLowerCase();
    let cursor = 0;
    let hit = lower.indexOf(needle, cursor);
    if (hit === -1) continue;
    const frag = doc.createDocumentFragment();
    while (hit !== -1 && matchIdx < 500) {
      if (hit > cursor) {
        frag.appendChild(doc.createTextNode(original.slice(cursor, hit)));
      }
      const mark = doc.createElement("mark");
      mark.setAttribute("data-match-idx", String(matchIdx));
      mark.setAttribute("class", "rounded bg-tone-amber/35 px-0.5 text-inherit");
      mark.textContent = original.slice(hit, hit + needle.length);
      frag.appendChild(mark);
      matchIdx += 1;
      cursor = hit + needle.length;
      hit = lower.indexOf(needle, cursor);
    }
    if (cursor < original.length) {
      frag.appendChild(doc.createTextNode(original.slice(cursor)));
    }
    textNode.parentNode?.replaceChild(frag, textNode);
  }
  return { html: doc.body.innerHTML, count: matchIdx };
}
