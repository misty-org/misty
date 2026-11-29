(function () {
  "use strict";
  var port = null;
  var DEFAULT_POINT_MS = 150;
  var ACTING = "data-misty-acting";
  var callsRunning = 0;
  var markedActing = false;
  var holdUntil = 0;
  var HOLD_LIMIT = 30000;

  function visible(element) {
    var box = element.getBoundingClientRect();
    return box.width > 0 && box.height > 0 && box.bottom > 0 && box.right > 0 &&
      box.top < window.innerHeight && box.left < window.innerWidth;
  }

  function harnessActing() {
    return !!document.documentElement && document.documentElement.hasAttribute(ACTING);
  }

  function agentActing() {
    return callsRunning > 0 || holding() || harnessActing();
  }

  function callStarted() {
    callsRunning++;
    var root = document.documentElement;
    if (root && !root.hasAttribute(ACTING)) {
      root.setAttribute(ACTING, "");
      markedActing = true;
    }
  }

  function callEnded() {
    callsRunning--;
    if (callsRunning > 0 || !markedActing) return;
    markedActing = false;
    if (document.documentElement) document.documentElement.removeAttribute(ACTING);
  }

  window.mistyScreen = Object.freeze({ agentActing: agentActing });

  function ownContext() {
    var tools = new Map();
    var context = new EventTarget();
    var handler = null;
    var changed = function () {
      var event = new Event("toolchange");
      context.dispatchEvent(event);
    };
    Object.defineProperty(context, "ontoolchange", {
      get: function () { return handler; },
      set: function (next) {
        if (handler) context.removeEventListener("toolchange", handler);
        handler = typeof next === "function" ? next : null;
        if (handler) context.addEventListener("toolchange", handler);
      },
    });
    context.registerTool = function (tool, options) {
      var name = tool && tool.name;
      if (typeof name !== "string" || !/^[A-Za-z0-9_.-]{1,128}$/.test(name)) {
        return Promise.reject(new DOMException("A tool's name is 1 to 128 letters, digits, _, - or .", "InvalidStateError"));
      }
      if (typeof tool.description !== "string" || !tool.description) {
        return Promise.reject(new DOMException("A tool needs a description.", "InvalidStateError"));
      }
      if (typeof tool.execute !== "function") {
        return Promise.reject(new DOMException("A tool needs execute.", "InvalidStateError"));
      }
      if (tools.has(name)) return Promise.reject(new DOMException(name + " is already registered.", "InvalidStateError"));
      var signal = options && options.signal;
      if (signal && signal.aborted) return Promise.resolve();
      tools.set(name, tool);
      if (signal) {
        signal.addEventListener("abort", function () {
          if (tools.get(name) !== tool) return;
          tools.delete(name);
          changed();
        }, { once: true });
      }
      changed();
      return Promise.resolve();
    };
    context.getTools = function () {
      return Promise.resolve(Array.from(tools.values()).sort(function (a, b) {
        return a.name < b.name ? -1 : a.name > b.name ? 1 : 0;
      }).map(function (tool) {
        return {
          name: tool.name,
          title: tool.title,
          description: tool.description,
          inputSchema: tool.inputSchema,
          outputSchema: tool.outputSchema,
          annotations: tool.annotations,
          phrase: typeof tool.phrase === "string" ? tool.phrase : undefined,
          origin: location.origin,
        };
      }));
    };
    context.executeTool = function (described, input, options) {
      var tool = tools.get(described && described.name);
      if (!tool) return Promise.reject(new DOMException("There is no tool called " + (described && described.name) + ".", "NotFoundError"));
      var signal = (options && options.signal) || new AbortController().signal;
      return Promise.resolve()
        .then(function () { return tool.execute(input || {}, { signal: signal }); })
        .then(function (result) { return JSON.stringify(result === undefined ? null : result); });
    };
    context.waitForToolsUntil = function (promise) {
      Promise.resolve(promise).then(changed, changed);
    };
    context.__mistyTool = function (name) {
      return tools.get(name);
    };
    return context;
  }

  if (!document.modelContext) {
    try {
      Object.defineProperty(document, "modelContext", { value: ownContext(), configurable: true });
    } catch (error) {
    }
  }

  function listTools() {
    var context = document.modelContext;
    var fromContext = context && typeof context.getTools === "function"
      ? Promise.resolve(context.getTools()).catch(function () { return []; })
      : Promise.resolve([]);
    return fromContext.then(function (tools) {
      var listed = (tools || []).map(function (tool) {
        return {
          name: tool.name,
          title: tool.title,
          description: tool.description,
          inputSchema: tool.inputSchema || { type: "object" },
          outputSchema: tool.outputSchema,
          annotations: tool.annotations,
          phrase: tool.phrase,
        };
      });
      var adapter = window.mistyAdapter;
      var names = new Set(listed.map(function (tool) { return tool.name; }));
      (adapter && Array.isArray(adapter.tools) ? adapter.tools : []).forEach(function (tool) {
        if (tool && !names.has(tool.name)) listed.push(tool);
      });
      return { tools: listed };
    });
  }

  var running = new Map();

  function spotOf(where) {
    if (where && typeof where.getBoundingClientRect === "function") where = where.getBoundingClientRect();
    if (where && typeof where.width === "number" && typeof where.left === "number") {
      return {
        x: (where.left + where.width / 2) / window.innerWidth,
        y: (where.top + where.height / 2) / window.innerHeight,
      };
    }
    if (where && typeof where.x === "number" && typeof where.y === "number" && where.x >= 0 && where.x <= 1 &&
      where.y >= 0 && where.y <= 1) {
      return { x: where.x, y: where.y };
    }
    return null;
  }

  function workspace() {
    var canvases = Array.prototype.slice.call(document.querySelectorAll("canvas")).filter(visible);
    canvases.sort(function (a, b) {
      var first = a.getBoundingClientRect();
      var second = b.getBoundingClientRect();
      return second.width * second.height - first.width * first.height;
    });
    return canvases[0] || { x: 0.5, y: 0.5 };
  }

  function pointerFor(call, quiet, doing) {
    var pointed = false;
    var tell = function (where, what) {
      var spot = spotOf(where) || spotOf(workspace());
      if (!port || !call || !spot) return;
      pointed = true;
      port.postMessage({ t: "point", call: call, x: spot.x, y: spot.y, doing: typeof what === "string" ? what : undefined });
    };
    var fallback = function () {
      if (!quiet && !pointed) tell(workspace(), doing);
    };
    var timer = setTimeout(fallback, DEFAULT_POINT_MS);
    return {
      point: tell,
      finish: function () {
        clearTimeout(timer);
        fallback();
      },
    };
  }

  function doingOf(name, title) {
    if (typeof title === "string" && title) return title;
    var words = name.replace(/[_.-]+/g, " ").trim();
    return words.charAt(0).toUpperCase() + words.slice(1);
  }

  function callTool(args) {
    var name = String(args.name || "");
    var input = args.args && typeof args.args === "object" ? args.args : {};
    var agent = args.agent && typeof args.agent.id === "string" ? { id: args.agent.id, name: String(args.agent.name || "Agent") } : null;
    var context = document.modelContext;
    var own = context && typeof context.__mistyTool === "function" ? context.__mistyTool(name) : null;
    var fast = args.fast === true;
    var pointer = pointerFor(args.call ? String(args.call) : "", args.quiet === true, doingOf(name, args.title || own && own.title));
    callStarted();
    var done = function () {
      callEnded();
      pointer.finish();
    };
    if (own) {
      var controller = new AbortController();
      if (args.call) running.set(String(args.call), controller);
      return Promise.resolve()
        .then(function () { return own.execute(input, { signal: controller.signal, agent: agent, point: pointer.point, fast: fast }); })
        .finally(function () {
          if (args.call) running.delete(String(args.call));
          done();
        });
    }
    return Promise.resolve()
      .then(function () { return otherTool(context, name, input, agent, pointer.point, fast); })
      .finally(done);
  }

  function otherTool(context, name, input, agent, point, fast) {
    if (context && typeof context.executeTool === "function" && typeof context.getTools === "function") {
      return Promise.resolve(context.getTools()).then(function (tools) {
        var found = (tools || []).filter(function (tool) { return tool.name === name; })[0];
        if (!found) return adapterCall(name, input, agent, point, fast);
        return context.executeTool(found, input).then(function (text) {
          try {
            return JSON.parse(text);
          } catch (error) {
            return text;
          }
        });
      });
    }
    return adapterCall(name, input, agent, point, fast);
  }

  function adapterCall(name, input, agent, point, fast) {
    var adapter = window.mistyAdapter;
    if (!adapter || typeof adapter.call !== "function") throw new Error("This app has no tool called " + name + ".");
    return adapter.call(name, input, { agent: agent, point: point, fast: fast });
  }

  function holding() {
    return Date.now() < holdUntil;
  }

  function hold(args) {
    holdUntil = args.on ? Date.now() + HOLD_LIMIT : 0;
    return { holding: holding() };
  }

  function scrollsBy(element, dx, dy) {
    var style = getComputedStyle(element);
    var down = dy !== 0 && /(auto|scroll|overlay)/.test(style.overflowY) &&
      (dy > 0 ? element.scrollTop + element.clientHeight < element.scrollHeight : element.scrollTop > 0);
    var across = dx !== 0 && /(auto|scroll|overlay)/.test(style.overflowX) &&
      (dx > 0 ? element.scrollLeft + element.clientWidth < element.scrollWidth : element.scrollLeft > 0);
    return down || across;
  }

  function personScroll(args) {
    var dx = Number(args.dx) || 0;
    var dy = Number(args.dy) || 0;
    var at = { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 2) };
    var under = document.elementFromPoint(at.x, at.y) || document.scrollingElement || document.body;
    var wheel = new WheelEvent("wheel", { bubbles: true, cancelable: true, composed: true, clientX: at.x, clientY: at.y,
      deltaX: dx, deltaY: dy, deltaMode: 0, view: window });
    if (!under.dispatchEvent(wheel)) return { scrolled: true };
    var element = under;
    while (element && element !== document.body && element !== document.documentElement && !scrollsBy(element, dx, dy)) {
      element = element.parentElement;
    }
    if (!element || element === document.body || element === document.documentElement) {
      element = document.scrollingElement || document.documentElement;
    }
    element.scrollBy({ left: dx, top: dy });
    return { scrolled: true };
  }

  function caretAt(x, y) {
    var px = Math.round(Number(x) * window.innerWidth);
    var py = Math.round(Number(y) * window.innerHeight);
    if (typeof document.caretRangeFromPoint === "function") return document.caretRangeFromPoint(px, py);
    if (typeof document.caretPositionFromPoint === "function") {
      var position = document.caretPositionFromPoint(px, py);
      if (!position) return null;
      var range = document.createRange();
      range.setStart(position.offsetNode, position.offset);
      return range;
    }
    return null;
  }

  function personSelect(args) {
    var selection = window.getSelection();
    if (!selection) return { text: "" };
    if (args.x1 === args.x2 && args.y1 === args.y2) {
      selection.removeAllRanges();
      return { text: "" };
    }
    var first = caretAt(args.x1, args.y1);
    var second = caretAt(args.x2, args.y2);
    if (!first || !second) return { text: String(selection) };
    var forward = first.compareBoundaryPoints(Range.START_TO_START, second) <= 0;
    var from = forward ? first : second;
    var to = forward ? second : first;
    var range = document.createRange();
    range.setStart(from.startContainer, from.startOffset);
    range.setEnd(to.startContainer, to.startOffset);
    selection.removeAllRanges();
    selection.addRange(range);
    return { text: String(selection) };
  }

  function personCopied() {
    return { text: String(window.getSelection() || "") };
  }

  function cancelTool(args) {
    var controller = running.get(String(args.call || ""));
    if (controller) controller.abort(new DOMException("The agent stopped this call.", "AbortError"));
    return { cancelled: !!controller };
  }

  var commands = {
    hold: hold,
    "person.scroll": personScroll, "person.select": personSelect, "person.copied": personCopied,
    "tools.list": listTools, "tools.call": callTool, "tools.cancel": cancelTool,
  };

  function personInput(event) {
    if (!event.isTrusted || holding()) return;
    var now = Date.now();
    if (!port) return;
    if (now - (personInput.told || 0) < 500) return;
    personInput.told = now;
    port.postMessage({ t: "input" });
  }
  window.addEventListener("pointerdown", personInput, true);
  window.addEventListener("keydown", personInput, true);

  function toolsChanged() {
    if (port) port.postMessage({ t: "tools" });
  }
  if (document.modelContext && typeof document.modelContext.addEventListener === "function") {
    document.modelContext.addEventListener("toolchange", toolsChanged);
  }

  function attach(next) {
    port = next;
    port.onmessage = function (message) {
      var frameIn = message.data;
      if (!frameIn || frameIn.t !== "cmd" || typeof frameIn.id !== "number") return;
      var run = commands[frameIn.name];
      var fail = function (error) {
        port.postMessage({ t: "cmd-res", id: frameIn.id, ok: false, error: String(error && error.message || error) });
      };
      try {
        if (!run) throw new Error("Misty's screen helper doesn't know " + frameIn.name + ".");
        Promise.resolve(run(frameIn.args || {})).then(function (result) {
          port.postMessage({ t: "cmd-res", id: frameIn.id, ok: true, result: result });
        }, fail);
      } catch (error) {
        fail(error);
      }
    };
    toolsChanged();
  }

  window.addEventListener("message", function (event) {
    var data = event.data;
    if (event.source !== window.parent || !data || data.type !== "misty:screen" || !event.ports[0]) return;
    attach(event.ports[0]);
  });
})();
