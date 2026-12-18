// Sandboxed Orca declarative guest runtime served at /__orca/orca-runtime.mjs.
// Zero external dependencies; bridges both Tauri isolated child webviews and sandboxed iframes.

export const Stack = "Stack";
export const Row = "Row";
export const Box = "Box";
export const Grid = "Grid";
export const Toolbar = "Toolbar";
export const Text = "Text";
export const Heading = "Heading";
export const Badge = "Badge";
export const Card = "Card";
export const Callout = "Callout";
export const Separator = "Separator";
export const Progress = "Progress";
export const Spinner = "Spinner";
export const Skeleton = "Skeleton";
export const EmptyState = "EmptyState";
export const RelativeTime = "RelativeTime";
export const Link = "Link";
export const Code = "Code";
export const CodeView = "CodeView";
export const Markdown = "Markdown";
export const Image = "Image";
export const KeyValue = "KeyValue";
export const List = "List";
export const ListItem = "ListItem";
export const Table = "Table";
export const Tree = "Tree";
export const Tabs = "Tabs";
export const Tab = "Tab";
export const Collapsible = "Collapsible";
export const Field = "Field";
export const Button = "Button";
export const IconButton = "IconButton";
export const Input = "Input";
export const Textarea = "Textarea";
export const Switch = "Switch";
export const Checkbox = "Checkbox";
export const RadioGroup = "RadioGroup";
export const Slider = "Slider";
export const Select = "Select";

export const Fragment = Symbol.for("orca.fragment");

export const ui = { catalog: 4 };

export const env = {
  workspace: null,
  plugin: null,
  panel: null,
  visible: true,
};

let activeTracker = null;
const atoms = [];
const listeners = new Map();
let rootComponent = null;
let runtimeState = {
  documentId: "doc",
  revision: 0,
  lastAckRevision: 0,
  hydrated: false,
  scheduled: false,
  callbacks: new Map(),
  snapshot: null,
  postEvent: () => {},
  callHost: () => Promise.reject(new Error("Declarative runtime is not installed.")),
};

function flattenChildren(input, out = []) {
  for (const item of input) {
    if (Array.isArray(item)) {
      flattenChildren(item, out);
    } else if (item !== null && item !== undefined && typeof item !== "boolean") {
      out.push(item);
    }
  }
  return out;
}

export function h(type, props, ...children) {
  return {
    type,
    props: props && typeof props === "object" ? { ...props } : {},
    children: flattenChildren(children),
  };
}

export function jsx(type, props) {
  const { children, ...rest } = props && typeof props === "object" ? props : {};
  const list = children === undefined ? [] : Array.isArray(children) ? children : [children];
  return { type, props: rest, children: flattenChildren(list) };
}

export const jsxs = jsx;
export const jsxDEV = jsx;

export function atom(initial, opts = {}) {
  const cell = {
    kind: "atom",
    value: initial,
    version: 0,
    key: typeof opts?.key === "string" ? opts.key : null,
    persist: opts?.persist === true || typeof opts?.persist === "string" ? opts.persist : false,
    subs: new Set(),
  };
  atoms.push(cell);
  return cell;
}

export function derived(fn) {
  return { kind: "derived", fn };
}

export function read(cell) {
  if (!cell || typeof cell !== "object") return cell;
  if (cell.kind === "derived") return cell.fn();
  if (activeTracker && cell.subs) cell.subs.add(activeTracker);
  return cell.value;
}

export function set(cell, next) {
  if (!cell || cell.kind !== "atom") return;
  if (Object.is(cell.value, next)) return;
  cell.value = next;
  cell.version += 1;
  if (cell.persist && cell.key) {
    runtimeState.postEvent("ui.persist", {
      entries: [
        {
          scope: typeof cell.persist === "string" ? cell.persist : "panel",
          key: cell.key,
          version: cell.version,
          value: next,
        },
      ],
    });
  } else if (cell.key) {
    runtimeState.postEvent("ui.retain", {
      entries: [{ key: cell.key, version: cell.version, value: next }],
    });
  }
  scheduleRender();
}

export function update(cell, fn) {
  set(cell, fn(read(cell)));
}

export function on(event, handler) {
  if (typeof handler !== "function") return () => {};
  let setForEvent = listeners.get(event);
  if (!setForEvent) {
    setForEvent = new Set();
    listeners.set(event, setForEvent);
  }
  setForEvent.add(handler);
  return () => setForEvent.delete(handler);
}

function emitLocal(event, payload) {
  const handlers = listeners.get(event);
  if (!handlers) return;
  for (const fn of handlers) {
    try {
      fn(payload);
    } catch (err) {
      reportError(err);
    }
  }
}

export const host = {
  call(method, params, opts) {
    return runtimeState.callHost(method, params ?? {}, opts);
  },
};

export const api = (method, params, opts) => host.call(method, params, opts);

export const shell = {
  openExternal: (url) => host.call("shell.openExternal", { url }),
};

export const files = {
  saveAs: (params) => host.call("files.saveAs", params),
};

export const plugin = {
  request: (name, params) => host.call("plugin.request", { name, params }),
};

export const storage = {
  get: (key) => host.call("storage.get", { key }),
  set: (key, value) => host.call("storage.set", { key, value }),
  delete: (key) => host.call("storage.delete", { key }),
  keys: () => host.call("storage.keys", {}),
};

export const settings = {
  get: () => host.call("settings.get", {}),
  set: (key, value) => host.call("settings.set", { key, value }),
};

export const secrets = {
  get: (key) => host.call("secrets.get", { key }),
  set: (key, value) => host.call("secrets.set", { key, value }),
  delete: (key) => host.call("secrets.delete", { key }),
  protection: () => host.call("secrets.protection", {}),
};

function reportError(err) {
  const message = String((err && err.message) || err || "Plugin panel error").slice(0, 4096);
  runtimeState.postEvent("ui.error", { revision: runtimeState.revision, message });
}

function serializeNode(node, nextCallbacks, counter) {
  if (node === null || node === undefined || typeof node === "boolean") return null;
  if (typeof node === "string" || typeof node === "number") return node;
  if (Array.isArray(node)) {
    const children = node
      .map((child) => serializeNode(child, nextCallbacks, counter))
      .filter((child) => child !== null);
    return { type: "Stack", props: {}, children };
  }
  if (typeof node !== "object") return String(node);
  if (node.type === Fragment) {
    const children = (node.children || [])
      .map((child) => serializeNode(child, nextCallbacks, counter))
      .filter((child) => child !== null);
    return { type: "Stack", props: {}, children };
  }
  if (typeof node.type === "function") {
    const rendered = node.type({ ...(node.props || {}), children: node.children });
    return serializeNode(rendered, nextCallbacks, counter);
  }
  const outProps = {};
  for (const [key, val] of Object.entries(node.props || {})) {
    if (val === undefined) continue;
    if (typeof val === "function") {
      const id = `cb_${counter.n++}`;
      nextCallbacks.set(id, val);
      outProps[key] = { $callback: id };
    } else {
      outProps[key] = val;
    }
  }
  const children = (node.children || [])
    .map((child) => serializeNode(child, nextCallbacks, counter))
    .filter((child) => child !== null);
  return { type: String(node.type), props: outProps, children };
}

function renderNow() {
  runtimeState.scheduled = false;
  if (!rootComponent || !runtimeState.hydrated) return;
  const nextCallbacks = new Map();
  const counter = { n: 1 };
  const prevTracker = activeTracker;
  activeTracker = renderNow;
  try {
    const vnode =
      typeof rootComponent === "function" ? rootComponent({ env, ui }) : rootComponent;
    const tree = serializeNode(vnode, nextCallbacks, counter);
    if (!tree) return;
    runtimeState.callbacks = nextCallbacks;
    runtimeState.revision += 1;
    runtimeState.postEvent("ui.render", {
      revision: runtimeState.revision,
      tree,
    });
  } catch (err) {
    reportError(err);
  } finally {
    activeTracker = prevTracker;
  }
}

function scheduleRender() {
  if (runtimeState.scheduled || !runtimeState.hydrated) return;
  runtimeState.scheduled = true;
  Promise.resolve().then(renderNow);
}

export function mount(root) {
  rootComponent = root;
  if (runtimeState.hydrated) scheduleRender();
}

function unwrapIncoming(raw) {
  if (!raw || typeof raw !== "object") return null;
  if (raw.orca === 1 && raw.kind === "evt" && typeof raw.event === "string") {
    const payload = raw.payload && typeof raw.payload === "object" ? raw.payload : {};
    return { evt: raw.event, payload };
  }
  if (typeof raw.evt === "string") {
    return { evt: raw.evt, payload: raw };
  }
  return null;
}

function handleHostMessage(raw) {
  const msg = unwrapIncoming(raw);
  if (!msg) return;
  const { evt, payload } = msg;
  if (payload.document && payload.document !== runtimeState.documentId) return;

  if (evt === "ui.hydrate") {
    const ctx = payload.context && typeof payload.context === "object" ? payload.context : payload;
    if (ctx.workspace !== undefined) env.workspace = ctx.workspace;
    if (ctx.plugin !== undefined) env.plugin = ctx.plugin;
    if (ctx.panel !== undefined) env.panel = ctx.panel;
    if (typeof ctx.visible === "boolean") env.visible = ctx.visible;
    const memory = ctx.memory && typeof ctx.memory === "object" ? ctx.memory : null;
    if (memory) {
      for (const cell of atoms) {
        if (cell.key && Object.prototype.hasOwnProperty.call(memory, cell.key)) {
          cell.value = memory[cell.key];
        }
      }
    }
    runtimeState.hydrated = true;
    renderNow();
    return;
  }

  if (evt === "ui.event") {
    const cb = runtimeState.callbacks.get(payload.callback);
    if (typeof cb === "function") {
      try {
        const res = cb(...(Array.isArray(payload.args) ? payload.args : []));
        if (res && typeof res.then === "function") {
          res.catch(reportError);
        }
      } catch (err) {
        reportError(err);
      }
    }
    return;
  }

  if (evt === "ui.visibility") {
    if (typeof payload.visible === "boolean") {
      env.visible = payload.visible;
      emitLocal("visibility", { visible: env.visible });
    }
    return;
  }

  if (evt === "ui.ack") {
    if (typeof payload.revision === "number") {
      runtimeState.lastAckRevision = payload.revision;
    }
    return;
  }

  if (evt === "ui.snapshot") {
    runtimeState.snapshot = atoms.map((cell) => cell.value);
    return;
  }

  if (evt === "ui.restore" && Array.isArray(runtimeState.snapshot)) {
    atoms.forEach((cell, index) => {
      if (index < runtimeState.snapshot.length) {
        cell.value = runtimeState.snapshot[index];
      }
    });
    renderNow();
    return;
  }

  emitLocal(evt, payload);
}

export function installOrcaDeclarativeRuntime(options = {}) {
  const documentId =
    typeof options.documentId === "string" && options.documentId ? options.documentId : "doc";
  const awaitHydration = options.awaitHydration !== false;
  let nextReqId = 1;
  const pending = new Map();

  const tauriInvoke =
    typeof window !== "undefined" &&
    window.__TAURI_INTERNALS__ &&
    typeof window.__TAURI_INTERNALS__.invoke === "function"
      ? window.__TAURI_INTERNALS__.invoke.bind(window.__TAURI_INTERNALS__)
      : null;

  const postEvent = (evt, payload = {}) => {
    const body = { document: documentId, ...payload };
    if (tauriInvoke) {
      void tauriInvoke("plugin:plugin-bridge|call", {
        method: evt,
        params: body,
        kind: "evt",
      }).catch(() => {});
    } else if (typeof window !== "undefined" && window.parent) {
      window.parent.postMessage({ orca: 1, kind: "evt", event: evt, payload: body }, "*");
    }
  };

  const callHost = async (method, params = {}, opts = {}) => {
    const id = nextReqId++;
    const userActivation = Boolean(globalThis.navigator?.userActivation?.isActive);
    if (tauriInvoke) {
      const response = await tauriInvoke("plugin:plugin-bridge|call", {
        method,
        params,
        kind: "req",
        requestId: id,
        timeoutMs: typeof opts?.timeoutMs === "number" ? opts.timeoutMs : undefined,
        userActivation,
      });
      if (response && typeof response === "object" && response.error) {
        const err = new Error(response.error.message || `Host call '${method}' failed.`);
        err.code = response.error.code || "action_failed";
        throw err;
      }
      return response && typeof response === "object" ? response.result : response;
    }
    return await new Promise((resolve, reject) => {
      pending.set(id, { resolve, reject });
      window.parent.postMessage({ orca: 1, kind: "req", id, method, params }, "*");
    });
  };

  runtimeState = {
    documentId,
    revision: 0,
    lastAckRevision: 0,
    hydrated: !awaitHydration,
    scheduled: false,
    callbacks: new Map(),
    snapshot: null,
    postEvent,
    callHost,
  };

  if (typeof window !== "undefined") {
    window.__mistyPluginReceive = (msg) => {
      handleHostMessage(msg);
    };
    window.addEventListener("message", (event) => {
      const msg = event.data;
      if (msg && typeof msg === "object" && msg.orca === 1 && msg.kind === "res") {
        const waiter = pending.get(msg.id);
        if (waiter) {
          pending.delete(msg.id);
          if (msg.error) {
            const err = new Error(msg.error.message || "Plugin host call failed.");
            err.code = msg.error.code || "action_failed";
            waiter.reject(err);
          } else {
            waiter.resolve(msg.result);
          }
        }
        return;
      }
      handleHostMessage(msg);
    });
  }

  postEvent("ui.ready", {});

  return {
    boot(mod) {
      const candidate =
        mod && typeof mod === "object" && "default" in mod
          ? mod.default
          : mod && typeof mod === "object" && typeof mod.render === "function"
            ? mod.render
            : mod;
      if (candidate !== undefined && candidate !== null) {
        mount(candidate);
      }
      if (runtimeState.hydrated) renderNow();
    },
    report: reportError,
    renderNow,
  };
}
