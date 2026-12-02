(() => {
    const key = Symbol.for("misty.webmcp");
    if (window[key])
        return;
    Object.defineProperty(window, key, { value: true });
    const ACTING = "data-misty-acting";
    const POINT_AFTER_MS = 150;
    const native = navigator.modelContext || document.modelContext;
    const tools = new Map();
    const events = new EventTarget();
    const changed = () => events.dispatchEvent(new Event("toolchange"));
    const describe = (tool) => ({
        name: tool.name,
        title: tool.title,
        description: tool.description,
        inputSchema: tool.inputSchema || { type: "object" },
        outputSchema: tool.outputSchema,
        annotations: tool.annotations,
        phrase: typeof tool.phrase === "string" ? tool.phrase : undefined,
    });
    const context = native || {
        registerTool(tool, options) {
            const name = String(tool?.name || "");
            if (!/^[A-Za-z0-9_.-]{1,128}$/.test(name))
                return Promise.reject(new TypeError("A tool needs a name of letters, digits, _, . or -."));
            if (typeof tool.execute !== "function")
                return Promise.reject(new TypeError("A tool needs execute."));
            const unregister = () => { if (tools.get(name) === tool) {
                tools.delete(name);
                changed();
            } };
            const registered = Object.assign(Promise.resolve(), { unregister });
            if (options?.signal?.aborted)
                return registered;
            tools.set(name, tool);
            options?.signal?.addEventListener("abort", unregister, { once: true });
            changed();
            return registered;
        },
        unregisterTool(name) {
            if (tools.delete(String(name)))
                changed();
        },
        provideContext(given) {
            tools.clear();
            for (const tool of given?.tools || [])
                if (tool?.name && typeof tool.execute === "function")
                    tools.set(String(tool.name), tool);
            changed();
        },
        clearContext() {
            tools.clear();
            changed();
        },
        getTools() {
            return [...tools.values()].map(describe);
        },
        async executeTool(described, input, options) {
            const tool = tools.get(described?.name ?? described);
            if (!tool)
                throw new Error(`There is no tool called ${described?.name ?? described}.`);
            return tool.execute(input || {}, { requestUserInteraction: async (run) => run(), ...options });
        },
        addEventListener: (...args) => events.addEventListener(...args),
        removeEventListener: (...args) => events.removeEventListener(...args),
    };
    if (!native) {
        for (const owner of [navigator, document]) {
            try {
                Object.defineProperty(owner, "modelContext", { value: context, configurable: true });
            }
            catch { }
        }
    }
    const answer = (type, detail) => document.dispatchEvent(new CustomEvent(type, { detail: JSON.stringify(detail) }));
    context.addEventListener?.("toolchange", () => answer("misty:webmcp-changed", {}));
    let running = 0;
    let marked = false;
    const callStarted = () => {
        running++;
        const root = document.documentElement;
        if (root && !root.hasAttribute(ACTING)) {
            root.setAttribute(ACTING, "");
            marked = true;
        }
    };
    const callEnded = () => {
        running--;
        if (running > 0 || !marked)
            return;
        marked = false;
        document.documentElement?.removeAttribute(ACTING);
    };
    const visible = (element) => {
        const box = element.getBoundingClientRect();
        return box.width > 0 && box.height > 0 && box.bottom > 0 && box.right > 0 &&
            box.top < innerHeight && box.left < innerWidth;
    };
    const workspace = () => {
        const canvases = [...document.querySelectorAll("canvas")].filter(visible);
        const area = (canvas) => { const box = canvas.getBoundingClientRect(); return box.width * box.height; };
        canvases.sort((a, b) => area(b) - area(a));
        return canvases[0] || { x: 0.5, y: 0.5 };
    };
    const spotOf = (where) => {
        if (where && typeof where.getBoundingClientRect === "function")
            where = where.getBoundingClientRect();
        if (where && typeof where.width === "number" && typeof where.left === "number") {
            return { x: (where.left + where.width / 2) / innerWidth, y: (where.top + where.height / 2) / innerHeight };
        }
        if (where && typeof where.x === "number" && typeof where.y === "number" &&
            where.x >= 0 && where.x <= 1 && where.y >= 0 && where.y <= 1)
            return { x: where.x, y: where.y };
        return null;
    };
    const doingOf = (name, title) => {
        if (typeof title === "string" && title)
            return title;
        const words = String(name).replace(/[_.-]+/g, " ").trim();
        return words.charAt(0).toUpperCase() + words.slice(1);
    };
    const pointerFor = (asked) => {
        let pointed = false;
        const call = typeof asked.call === "string" ? asked.call : "";
        const doing = doingOf(asked.name, asked.title);
        const point = (where, what) => {
            const spot = spotOf(where) || spotOf(workspace());
            if (!call || !spot)
                return;
            pointed = true;
            answer("misty:webmcp-point", { call, x: spot.x, y: spot.y, doing: typeof what === "string" ? what : undefined });
        };
        const rest = () => {
            if (!call)
                return;
            pointed = true;
            answer("misty:webmcp-point", { call, rest: true });
        };
        const fallback = () => {
            if (call && asked.quiet !== true && !pointed)
                point(workspace(), doing);
        };
        const timer = setTimeout(fallback, POINT_AFTER_MS);
        return { point, rest, finish: () => { clearTimeout(timer); fallback(); } };
    };
    const calls = new Map();
    document.addEventListener("misty:webmcp-list", async () => {
        try {
            const listed = await Promise.resolve(context.getTools?.() ?? []);
            answer("misty:webmcp-tools", { tools: (listed || []).map(describe) });
        }
        catch (error) {
            answer("misty:webmcp-tools", { tools: [], error: String(error?.message || error) });
        }
    });
    document.addEventListener("misty:webmcp-call", async (event) => {
        let asked;
        try {
            asked = JSON.parse(String(event.detail));
        }
        catch {
            return;
        }
        const controller = new AbortController();
        calls.set(asked.id, controller);
        const pointer = pointerFor(asked);
        callStarted();
        try {
            const listed = (await Promise.resolve(context.getTools?.() ?? [])) || [];
            const found = listed.find((tool) => tool.name === asked.name);
            if (!found)
                throw new Error(`This page has no tool called ${asked.name}.`);
            let result = await context.executeTool(found, asked.args || {}, {
                signal: controller.signal,
                agent: asked.agent || null,
                point: pointer.point,
                rest: pointer.rest,
                fast: asked.fast === true,
            });
            if (typeof result === "string") {
                try {
                    result = JSON.parse(result);
                }
                catch { }
            }
            pointer.finish();
            answer("misty:webmcp-result", { id: asked.id, ok: true, result: result === undefined ? null : result });
        }
        catch (error) {
            pointer.finish();
            answer("misty:webmcp-result", { id: asked.id, ok: false, error: String(error?.message || error) });
        }
        finally {
            calls.delete(asked.id);
            callEnded();
        }
    });
    document.addEventListener("misty:webmcp-cancel", (event) => {
        let asked;
        try {
            asked = JSON.parse(String(event.detail));
        }
        catch {
            return;
        }
        calls.get(asked.id)?.abort(new DOMException("The agent stopped this call.", "AbortError"));
    });
})();
