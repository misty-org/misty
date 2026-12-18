import { PLUGIN_DECLARATIVE_COMPONENT_PROPS } from "@plugin-protocol/plugins/declarative/plugin-declarative-message-names";
import type { PluginPanelEntry } from "./plugin_surfaces";

function escapeScriptJson(value: unknown): string {
  return JSON.stringify(value)
    .replaceAll("<", "\\u003c")
    .replaceAll("\u2028", "\\u2028")
    .replaceAll("\u2029", "\\u2029");
}

function toBase64Utf8(source: string): string {
  const bytes = new TextEncoder().encode(source);
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]!);
  }
  return btoa(binary);
}

const TAG_EXPORTS = Object.keys(PLUGIN_DECLARATIVE_COMPONENT_PROPS)
  .map((tag) => `export const ${tag} = ${JSON.stringify(tag)};`)
  .join("\n");

const IFRAME_ORCA_RUNTIME_SHIM = `
${TAG_EXPORTS}
export const Fragment = Symbol.for("orca.fragment");
export const ui = { catalog: 4 };
export const env = { workspace: null, plugin: null, panel: null, visible: true };
let rootFn = null, docId = "doc", rev = 0, hydrated = false, callbacks = new Map();
const post = (evt, payload = {}) => window.parent.postMessage({ orca: 1, kind: "evt", event: evt, payload: { document: docId, ...payload } }, "*");
const flat = (list, out = []) => { for (const x of list) Array.isArray(x) ? flat(x, out) : (x !== null && x !== undefined && typeof x !== "boolean" && out.push(x)); return out; };
export const h = (type, props, ...children) => ({ type, props: props || {}, children: flat(children) });
export const jsx = (type, props) => { const { children, ...rest } = props || {}; return { type, props: rest, children: flat(children === undefined ? [] : Array.isArray(children) ? children : [children]) }; };
export const jsxs = jsx;
export const jsxDEV = jsx;
export const atom = (value, opts = {}) => ({ kind: "atom", value, key: opts.key || null });
export const derived = (fn) => ({ kind: "derived", fn });
export const read = (cell) => (cell && cell.kind === "derived" ? cell.fn() : cell && cell.kind === "atom" ? cell.value : cell);
export const set = (cell, next) => { if (cell && cell.kind === "atom" && !Object.is(cell.value, next)) { cell.value = next; renderNow(); } };
export const update = (cell, fn) => set(cell, fn(read(cell)));
export const mount = (root) => { rootFn = root; if (hydrated) renderNow(); };
function ser(node, map, c) {
  if (node === null || node === undefined || typeof node === "boolean") return null;
  if (typeof node === "string" || typeof node === "number") return node;
  if (typeof node.type === "function") return ser(node.type({ ...(node.props || {}), children: node.children }), map, c);
  const props = {};
  for (const [k, v] of Object.entries(node.props || {})) {
    if (v === undefined) continue;
    if (typeof v === "function") { const id = "cb_" + (++c.n); map.set(id, v); props[k] = { $callback: id }; }
    else props[k] = v;
  }
  const children = (node.children || []).map((ch) => ser(ch, map, c)).filter((ch) => ch !== null);
  return { type: String(node.type), props, children };
}
function renderNow() {
  if (!rootFn || !hydrated) return;
  try {
    const next = new Map();
    const tree = ser(typeof rootFn === "function" ? rootFn({ env, ui }) : rootFn, next, { n: 0 });
    if (!tree) return;
    callbacks = next;
    rev += 1;
    post("ui.render", { revision: rev, tree });
  } catch (err) {
    post("ui.error", { revision: rev, message: String((err && err.message) || err).slice(0, 4096) });
  }
}
export function installOrcaDeclarativeRuntime(opts = {}) {
  docId = opts.documentId || "doc";
  hydrated = opts.awaitHydration === false;
  window.addEventListener("message", (event) => {
    const raw = event.data;
    if (!raw || typeof raw !== "object") return;
    const evt = raw.kind === "evt" ? raw.event : raw.evt;
    const body = raw.kind === "evt" ? (raw.payload || {}) : raw;
    if (body.document && body.document !== docId) return;
    if (evt === "ui.hydrate") { hydrated = true; renderNow(); }
    else if (evt === "ui.event") { const fn = callbacks.get(body.callback); if (fn) { try { fn(...(body.args || [])); } catch (e) { post("ui.error", { revision: rev, message: String(e && e.message || e) }); } } }
  });
  post("ui.ready", {});
  return { boot(mod) { const c = mod && typeof mod === "object" && "default" in mod ? mod.default : mod; if (c) mount(c); }, report(err) { post("ui.error", { revision: rev, message: String(err && err.message || err) }); } };
}
`;

export function createDeclarativeHydrateContext(
  panel: Pick<PluginPanelEntry, "pluginKey" | "pluginName" | "id" | "title">,
): Record<string, unknown> {
  return {
    visible: true,
    plugin: { id: panel.pluginKey, name: panel.pluginName },
    panel: { id: panel.id, title: panel.title },
  };
}

export function buildIframeDeclarativeHtml(documentId: string, entrySource: string): string {
  const runtimeUrl = `data:text/javascript;base64,${toBase64Utf8(IFRAME_ORCA_RUNTIME_SHIM)}`;
  const entryUrl = `data:text/javascript;base64,${toBase64Utf8(entrySource)}`;
  const importMap = escapeScriptJson({
    imports: {
      orca: runtimeUrl,
      "orca/jsx-runtime": runtimeUrl,
      "orca/jsx-dev-runtime": runtimeUrl,
    },
  });
  return [
    "<!doctype html><html><head><meta charset=\"utf-8\">",
    `<script type="importmap">${importMap}</script>`,
    "</head><body><script type=\"module\">",
    `const docId = ${escapeScriptJson(documentId)};`,
    `const runtimeMod = await import(${escapeScriptJson(runtimeUrl)});`,
    "const rt = runtimeMod.installOrcaDeclarativeRuntime({ documentId: docId, awaitHydration: true });",
    `try { await rt.boot(await import(${escapeScriptJson(entryUrl)})); } catch (err) { rt.report(err); }`,
    "</script></body></html>",
  ].join("");
}
