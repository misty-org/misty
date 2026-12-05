(() => {
    "use strict";
    if (window.top !== window)
        return;
    const token = __MISTY_APP_TOKEN__;
    const bytesPath = __MISTY_APP_BYTES__;
    const tokenHeader = __MISTY_APP_TOKEN_HEADER__;
    const limit = __MISTY_APP_LIMIT__;
    const bind = __WEB_API_HOST_SENDER__;
    const inline = 16384;
    const mark = "$mistyBytes";
    const sdkLane = "misty:init";
    const own = {
        fetch: window.fetch.bind(window),
        post: window.postMessage.bind(window),
        Channel: window.MessageChannel,
        stringify: JSON.stringify,
        parse: JSON.parse,
        timeout: window.setTimeout.bind(window),
        frame: window.requestAnimationFrame.bind(window),
        random: window.crypto.getRandomValues.bind(window.crypto),
        btoa: window.btoa.bind(window),
        atob: window.atob.bind(window),
        tag: Object.prototype.toString,
        has: Object.prototype.hasOwnProperty,
        keys: Object.keys,
        isArray: Array.isArray,
        define: Object.defineProperty,
        Encoder: window.TextEncoder,
        Decoder: window.TextDecoder,
        warn: console.warn.bind(console),
    };
    const newId = () => {
        const bytes = new Uint8Array(16);
        own.random(bytes);
        let text = "";
        for (let index = 0; index < bytes.length; index++)
            text += (bytes[index] + 256).toString(16).slice(1);
        return text;
    };
    const doc = newId();
    let poster = null;
    const sendText = (text) => {
        poster = poster || bind();
        if (!poster)
            return false;
        poster(text);
        return true;
    };
    const send = (fields) => sendText(own.stringify(Object.assign({ token: token, doc: doc }, fields)));
    const views = {
        Uint8Array: Uint8Array, Int8Array: Int8Array, Uint8ClampedArray: Uint8ClampedArray,
        Int16Array: Int16Array, Uint16Array: Uint16Array, Int32Array: Int32Array, Uint32Array: Uint32Array,
        Float32Array: Float32Array, Float64Array: Float64Array, DataView: DataView,
    };
    if (typeof BigInt64Array === "function") {
        views.BigInt64Array = BigInt64Array;
        views.BigUint64Array = BigUint64Array;
    }
    const kindOf = (value) => {
        const tag = own.tag.call(value).slice(8, -1);
        return tag === "ArrayBuffer" || own.has.call(views, tag) ? tag : "";
    };
    const bytesOf = (value, kind) => kind === "ArrayBuffer" ? new Uint8Array(value) : new Uint8Array(value.buffer, value.byteOffset, value.byteLength);
    const toBase64 = (bytes) => {
        let text = "";
        for (let at = 0; at < bytes.length; at += 32768)
            text += String.fromCharCode.apply(null, bytes.subarray(at, at + 32768));
        return own.btoa(text);
    };
    const fromBase64 = (text) => {
        const raw = own.atob(text);
        const bytes = new Uint8Array(raw.length);
        for (let index = 0; index < raw.length; index++)
            bytes[index] = raw.charCodeAt(index);
        return bytes;
    };
    const rebuild = (bytes, kind) => {
        const copy = bytes.slice();
        if (kind === "ArrayBuffer")
            return copy.buffer;
        if (kind === "Uint8Array")
            return copy;
        const View = views[kind];
        if (!View)
            throw new Error("Misty sent bytes of a kind the app can't read.");
        if (kind === "DataView")
            return new DataView(copy.buffer);
        return new View(copy.buffer, 0, copy.byteLength / View.BYTES_PER_ELEMENT);
    };
    const encode = (value, out, depth) => {
        if (depth > 64)
            throw new Error("That message is nested too deeply to reach Misty.");
        if (value === null || typeof value !== "object") {
            if (typeof value === "bigint" || typeof value === "function" || typeof value === "symbol")
                throw new Error("Misty can't take a " + typeof value + " from the app.");
            return value;
        }
        const kind = kindOf(value);
        if (kind) {
            const bytes = bytesOf(value, kind);
            if (bytes.byteLength <= inline)
                return { [mark]: toBase64(bytes), k: kind };
            const ref = newId();
            out.push({ ref: ref, bytes: bytes });
            return { [mark]: "", r: ref, k: kind };
        }
        if (own.isArray(value))
            return value.map((item) => encode(item, out, depth + 1));
        const tag = own.tag.call(value);
        if (tag !== "[object Object]")
            throw new Error("Misty can't take a " + tag.slice(8, -1) + " from the app.");
        const result = {};
        const names = own.keys(value);
        for (let index = 0; index < names.length; index++) {
            const item = value[names[index]];
            if (item !== undefined)
                result[names[index]] = encode(item, out, depth + 1);
        }
        return result;
    };
    const decode = async (value, load) => {
        if (value === null || typeof value !== "object")
            return value;
        if (own.isArray(value)) {
            const list = [];
            for (let index = 0; index < value.length; index++)
                list.push(await decode(value[index], load));
            return list;
        }
        if (own.has.call(value, mark))
            return rebuild(value.r ? await load(value.r) : fromBase64(value[mark]), value.k);
        const result = {};
        const names = own.keys(value);
        for (let index = 0; index < names.length; index++)
            result[names[index]] = await decode(value[names[index]], load);
        return result;
    };
    const load = (ref) => own.fetch(bytesPath + ref, { headers: { [tokenHeader]: token }, cache: "no-store" }).then((response) => {
        if (!response.ok)
            throw new Error("The bytes from Misty didn't arrive.");
        return response.arrayBuffer().then((buffer) => new Uint8Array(buffer));
    });
    const upload = (ref, bytes) => own.fetch(bytesPath + ref, { method: "POST", headers: { [tokenHeader]: token }, body: bytes, cache: "no-store" })
        .then((response) => {
        if (!response.ok)
            throw new Error("Misty couldn't take the app's bytes.");
    });
    const free = (refs) => {
        refs.forEach((ref) => own.fetch(bytesPath + ref, { method: "DELETE", headers: { [tokenHeader]: token }, cache: "no-store" }).catch(() => undefined));
    };
    const refsIn = (value, found, depth) => {
        if (value === null || typeof value !== "object" || depth > 64)
            return found;
        if (own.isArray(value)) {
            value.forEach((item) => refsIn(item, found, depth + 1));
            return found;
        }
        if (own.has.call(value, mark)) {
            if (typeof value.r === "string")
                found.push(value.r);
            return found;
        }
        own.keys(value).forEach((name) => refsIn(value[name], found, depth + 1));
        return found;
    };
    const utf8Length = (text) => (text.length * 3 <= limit ? text.length : new own.Encoder().encode(text).length);
    const readAwareness = (bytes) => {
        let at = 0;
        const varUint = () => {
            let value = 0;
            let scale = 1;
            for (;;) {
                const byte = bytes[at++];
                if (byte === undefined)
                    throw new Error("That presence update is cut short.");
                value += (byte & 127) * scale;
                if (byte < 128)
                    return value;
                scale *= 128;
            }
        };
        const entries = [];
        for (let count = varUint(); count > 0; count--) {
            const client = varUint();
            const clock = varUint();
            const length = varUint();
            if (at + length > bytes.length)
                throw new Error("That presence update is cut short.");
            entries.push({ client: client, clock: clock, state: bytes.subarray(at, at + length) });
            at += length;
        }
        return entries;
    };
    const writeAwareness = (entries) => {
        const out = [];
        const varUint = (value) => {
            while (value > 127) {
                out.push((value % 128) | 128);
                value = Math.floor(value / 128);
            }
            out.push(value);
        };
        varUint(entries.length);
        entries.forEach((entry) => {
            varUint(entry.client);
            varUint(entry.clock);
            varUint(entry.state.length);
            for (let index = 0; index < entry.state.length; index++)
                out.push(entry.state[index]);
        });
        return new Uint8Array(out);
    };
    const mergeAwareness = (updates) => {
        const latest = new Map();
        updates.forEach((update) => readAwareness(update).forEach((entry) => {
            const seen = latest.get(entry.client);
            if (!seen || entry.clock >= seen.clock)
                latest.set(entry.client, entry);
        }));
        return writeAwareness(Array.from(latest.values()));
    };
    const awarenessRoom = (lane, frame) => lane === sdkLane && frame && frame.t === "req" && frame.method === "room.awareness" &&
        frame.params && typeof frame.params.id === "string" && kindOf(frame.params.update)
        ? frame.params.id
        : null;
    const aliases = new Map();
    const subscribing = (lane, frame) => lane === sdkLane && frame && (frame.t === "sub" || frame.t === "unsub");
    const coalesce = (batch) => {
        const groups = new Map();
        let lap = 0;
        batch.forEach((item, index) => {
            if (subscribing(item.lane, item.frame)) {
                lap += 1;
                return;
            }
            const room = awarenessRoom(item.lane, item.frame);
            if (room === null)
                return;
            const key = lap + ":" + room;
            const group = groups.get(key) || [];
            group.push(index);
            groups.set(key, group);
        });
        const dropped = new Set();
        groups.forEach((indexes) => {
            if (indexes.length < 2)
                return;
            try {
                const updates = indexes.map((index) => bytesOf(batch[index].frame.params.update, kindOf(batch[index].frame.params.update)));
                const last = batch[indexes[indexes.length - 1]];
                const merged = mergeAwareness(updates);
                const others = indexes.slice(0, -1).map((index) => batch[index].frame.id);
                aliases.set(last.frame.id, others);
                last.frame = Object.assign({}, last.frame, { params: Object.assign({}, last.frame.params, { update: merged }) });
                indexes.slice(0, -1).forEach((index) => dropped.add(index));
            }
            catch (error) {
                return;
            }
        });
        return batch.filter((_, index) => !dropped.has(index));
    };
    const ports = new Map();
    const deliverLocal = (lane, frame) => {
        const port = ports.get(lane);
        if (!port)
            return;
        if (lane === sdkLane && frame && frame.t === "res" && aliases.has(frame.id)) {
            const others = aliases.get(frame.id);
            aliases.delete(frame.id);
            others.forEach((id) => port.postMessage(Object.assign({}, frame, { id: id })));
        }
        port.postMessage(frame);
    };
    const refuse = (item, error) => {
        const message = "Misty couldn't take this from the app: " + (error && error.message ? error.message : String(error));
        const frame = item.frame;
        if (item.lane === sdkLane && frame && typeof frame.id === "number") {
            if (frame.t === "req")
                return deliverLocal(item.lane, { t: "res", id: frame.id, ok: false, error: { code: "internal", message: message } });
            if (frame.t === "sub")
                return deliverLocal(item.lane, { t: "end", id: frame.id, error: { code: "internal", message: message } });
        }
        own.warn(message);
    };
    let outgoing = [];
    let scheduled = false;
    let sending = Promise.resolve();
    const flush = async (batch) => {
        const encoded = [];
        coalesce(batch).forEach((item) => {
            try {
                const out = [];
                const wire = [item.lane, encode(item.frame, out, 0)];
                encoded.push({ item: item, wire: wire, out: out });
            }
            catch (error) {
                refuse(item, error);
            }
        });
        if (!encoded.length)
            return;
        const settled = await Promise.all(encoded.map((entry) => Promise.allSettled(entry.out.map((part) => upload(part.ref, part.bytes)))));
        const ready = [];
        encoded.forEach((entry, index) => {
            const results = settled[index];
            const failed = results.find((result) => result.status === "rejected");
            const refs = entry.out.map((part) => part.ref);
            if (!failed)
                return ready.push({ item: entry.item, wire: entry.wire, refs: refs });
            free(refs.filter((_, position) => results[position].status === "fulfilled"));
            refuse(entry.item, failed.reason);
        });
        if (!ready.length)
            return;
        const sent = [];
        ready.forEach((entry) => entry.refs.forEach((ref) => sent.push(ref)));
        try {
            let text = own.stringify({ token: token, doc: doc, frames: ready.map((entry) => entry.wire) });
            if (utf8Length(text) > limit) {
                const ref = newId();
                await upload(ref, new own.Encoder().encode(own.stringify({ frames: ready.map((entry) => entry.wire) })));
                sent.push(ref);
                text = own.stringify({ token: token, doc: doc, json: ref });
            }
            if (!sendText(text))
                throw new Error("Misty isn't listening.");
        }
        catch (error) {
            free(sent);
            ready.forEach((entry) => refuse(entry.item, error));
        }
    };
    const schedule = () => {
        if (scheduled)
            return;
        scheduled = true;
        let done = false;
        const run = () => {
            if (done)
                return;
            done = true;
            scheduled = false;
            const batch = outgoing;
            outgoing = [];
            sending = sending.then(() => flush(batch)).catch(() => undefined);
        };
        own.frame(run);
        own.timeout(run, 16);
    };
    const queueOut = (lane, frame) => {
        outgoing.push({ lane: lane, frame: frame });
        schedule();
    };
    const screenLane = "misty:screen";
    const pageEvent = (type, detail) => document.dispatchEvent(new CustomEvent(type, { detail: own.stringify(detail) }));
    const detailOf = (event) => {
        try {
            return own.parse(String(event.detail));
        }
        catch (error) {
            return null;
        }
    };
    let screenPort = null;
    const listings = [];
    const results = new Map();
    let callCount = 0;
    document.addEventListener("misty:webmcp-tools", (event) => {
        const listed = detailOf(event);
        listings.splice(0).forEach((resolve) => resolve(listed && own.isArray(listed.tools) ? listed.tools : []));
    });
    document.addEventListener("misty:webmcp-result", (event) => {
        const answer = detailOf(event);
        const waiting = answer && results.get(answer.id);
        if (!waiting)
            return;
        results.delete(answer.id);
        waiting(answer);
    });
    document.addEventListener("misty:webmcp-changed", () => {
        if (screenPort)
            screenPort.postMessage({ t: "tools" });
    });
    document.addEventListener("misty:webmcp-point", (event) => {
        const spot = detailOf(event);
        if (screenPort && spot)
            screenPort.postMessage({ t: "point", call: spot.call, x: spot.x, y: spot.y, doing: spot.doing, rest: spot.rest === true });
    });
    const listTools = () => new Promise((resolve) => {
        listings.push((tools) => resolve({ tools: tools }));
        pageEvent("misty:webmcp-list", {});
    });
    const callTool = (args) => new Promise((resolve, reject) => {
        const id = "relay-" + (++callCount) + "-" + (typeof args.call === "string" ? args.call : "");
        results.set(id, (answer) => (answer.ok ? resolve(answer.result) : reject(new Error(answer.error || "The app's tool failed."))));
        const agent = args.agent && typeof args.agent.id === "string" ? { id: args.agent.id, name: String(args.agent.name || "Agent") } : null;
        pageEvent("misty:webmcp-call", {
            id: id, name: String(args.name || ""), args: args.args && typeof args.args === "object" ? args.args : {},
            agent: agent, call: typeof args.call === "string" ? args.call : "", quiet: args.quiet === true,
            title: typeof args.title === "string" ? args.title : undefined, fast: args.fast === true,
        });
    });
    const cancelTool = (args) => {
        let cancelled = false;
        results.forEach((_, id) => {
            if (id.endsWith("-" + String(args.call || ""))) {
                cancelled = true;
                pageEvent("misty:webmcp-cancel", { id: id });
            }
        });
        return { cancelled: cancelled };
    };
    const scrollsBy = (element, dx, dy) => {
        const style = getComputedStyle(element);
        const down = dy !== 0 && /(auto|scroll|overlay)/.test(style.overflowY) &&
            (dy > 0 ? element.scrollTop + element.clientHeight < element.scrollHeight : element.scrollTop > 0);
        const across = dx !== 0 && /(auto|scroll|overlay)/.test(style.overflowX) &&
            (dx > 0 ? element.scrollLeft + element.clientWidth < element.scrollWidth : element.scrollLeft > 0);
        return down || across;
    };
    const personScroll = (args) => {
        const dx = Number(args.dx) || 0;
        const dy = Number(args.dy) || 0;
        const at = { x: Math.round(window.innerWidth / 2), y: Math.round(window.innerHeight / 2) };
        const under = document.elementFromPoint(at.x, at.y) || document.scrollingElement || document.body;
        const wheel = new WheelEvent("wheel", { bubbles: true, cancelable: true, composed: true, clientX: at.x, clientY: at.y,
            deltaX: dx, deltaY: dy, deltaMode: 0, view: window });
        if (!under.dispatchEvent(wheel))
            return { scrolled: true };
        let element = under;
        while (element && element !== document.body && element !== document.documentElement && !scrollsBy(element, dx, dy)) {
            element = element.parentElement;
        }
        if (!element || element === document.body || element === document.documentElement) {
            element = document.scrollingElement || document.documentElement;
        }
        element.scrollBy({ left: dx, top: dy });
        return { scrolled: true };
    };
    const caretAt = (x, y) => {
        const px = Math.round(Number(x) * window.innerWidth);
        const py = Math.round(Number(y) * window.innerHeight);
        if (typeof document.caretRangeFromPoint === "function")
            return document.caretRangeFromPoint(px, py);
        if (typeof document.caretPositionFromPoint === "function") {
            const position = document.caretPositionFromPoint(px, py);
            if (!position)
                return null;
            const range = document.createRange();
            range.setStart(position.offsetNode, position.offset);
            return range;
        }
        return null;
    };
    const personSelect = (args) => {
        const selection = window.getSelection();
        if (!selection)
            return { text: "" };
        if (args.x1 === args.x2 && args.y1 === args.y2) {
            selection.removeAllRanges();
            return { text: "" };
        }
        const first = caretAt(args.x1, args.y1);
        const second = caretAt(args.x2, args.y2);
        if (!first || !second)
            return { text: String(selection) };
        const forward = first.compareBoundaryPoints(Range.START_TO_START, second) <= 0;
        const from = forward ? first : second;
        const to = forward ? second : first;
        const range = document.createRange();
        range.setStart(from.startContainer, from.startOffset);
        range.setEnd(to.startContainer, to.startOffset);
        selection.removeAllRanges();
        selection.addRange(range);
        return { text: String(selection) };
    };
    const screenCommands = {
        "tools.list": listTools,
        "tools.call": callTool,
        "tools.cancel": cancelTool,
        "person.scroll": personScroll,
        "person.select": personSelect,
        "person.copied": () => ({ text: String(window.getSelection() || "") }),
    };
    let toldInput = 0;
    const personInput = (event) => {
        if (!event.isTrusted || !screenPort)
            return;
        if (document.documentElement?.hasAttribute("data-misty-acting"))
            return;
        const now = Date.now();
        if (now - toldInput < 500)
            return;
        toldInput = now;
        screenPort.postMessage({ t: "input" });
    };
    window.addEventListener("pointerdown", personInput, true);
    window.addEventListener("keydown", personInput, true);
    const attachScreen = (port) => {
        screenPort = port;
        port.onmessage = (message) => {
            const asked = message.data;
            if (!asked || asked.t !== "cmd" || typeof asked.id !== "number")
                return;
            const fail = (error) => port.postMessage({ t: "cmd-res", id: asked.id, ok: false, error: String(error && error.message || error) });
            try {
                const run = screenCommands[asked.name];
                if (!run)
                    throw new Error("Misty's app page doesn't know " + asked.name + ".");
                Promise.resolve(run(asked.args || {})).then((result) => port.postMessage({ t: "cmd-res", id: asked.id, ok: true, result: result }), fail);
            }
            catch (error) {
                fail(error);
            }
        };
        port.postMessage({ t: "tools" });
    };
    let hubPort = null;
    let hubStart = null;
    let generation = 0;
    let nextWire = 1;
    const routes = new Map();
    const owners = new Map();
    const opening = [];
    const restarts = new Set();
    const toHub = (frame) => {
        if (hubPort)
            hubPort.postMessage(frame);
    };
    const tell = (channel, frame) => {
        try {
            if (channel.onmessage)
                channel.onmessage({ data: frame });
        }
        catch (error) {
            own.warn(error);
        }
    };
    const openVirtual = () => {
        const born = generation;
        const subs = new Map();
        let open = true;
        const live = () => open && born === generation;
        const channel = {
            onmessage: null,
            start() { },
            postMessage(frame) {
                if (!live() || !frame || typeof frame !== "object")
                    return;
                if ((frame.t === "req" || frame.t === "sub") && typeof frame.id === "number") {
                    const wire = nextWire++;
                    routes.set(wire, { channel: channel, local: frame.id });
                    if (frame.t === "sub")
                        subs.set(frame.id, wire);
                    return toHub(Object.assign({}, frame, { id: wire }));
                }
                if (frame.t === "unsub" && typeof frame.id === "number") {
                    const wire = subs.get(frame.id);
                    if (wire === undefined)
                        return;
                    subs.delete(frame.id);
                    routes.delete(wire);
                    return toHub({ t: "unsub", id: wire });
                }
                toHub(frame);
            },
            close() {
                if (!open)
                    return;
                const current = live();
                open = false;
                subs.forEach((wire) => {
                    routes.delete(wire);
                    if (current)
                        toHub({ t: "unsub", id: wire });
                });
                subs.clear();
                routes.forEach((route, wire) => {
                    if (route.channel === channel)
                        routes.delete(wire);
                });
                owners.delete(channel);
            },
        };
        owners.set(channel, subs);
        return { channel: channel, version: hubStart.version, versions: hubStart.versions };
    };
    const fromHub = (event) => {
        const frame = event.data;
        if (!frame || typeof frame !== "object")
            return;
        if (frame.t === "mcp")
            return owners.forEach((_, channel) => tell(channel, frame));
        const route = typeof frame.id === "number" ? routes.get(frame.id) : undefined;
        if (!route)
            return;
        if (frame.t === "res")
            routes.delete(frame.id);
        if (frame.t === "end") {
            routes.delete(frame.id);
            const subs = owners.get(route.channel);
            if (subs)
                subs.delete(route.local);
        }
        tell(route.channel, Object.assign({}, frame, { id: route.local }));
    };
    const attachHub = (port, message) => {
        const restarted = hubStart !== null;
        if (hubPort) {
            hubPort.onmessage = null;
            hubPort.close();
        }
        generation += 1;
        routes.clear();
        owners.clear();
        hubPort = port;
        hubStart = { version: message.version, versions: message.versions };
        port.onmessage = fromHub;
        port.start();
        opening.splice(0).forEach((resolve) => resolve(openVirtual()));
        older.splice(0).forEach((spare) => {
            spare.onmessage = null;
            spare.close();
        });
        olderHeard = false;
        offerOlder();
        if (!restarted)
            return;
        restarts.forEach((listener) => {
            try {
                listener(openVirtual());
            }
            catch (error) {
                own.warn(error);
            }
        });
    };
    const older = [];
    let olderHeard = false;
    const offerOlder = () => {
        if (!hubStart)
            return;
        const opened = openVirtual();
        const channel = new own.Channel();
        const port = channel.port1;
        older.push(port);
        opened.channel.onmessage = (event) => port.postMessage(event.data);
        port.onmessage = (event) => {
            olderHeard = true;
            opened.channel.postMessage(event.data);
        };
        own.post({ type: sdkLane, version: hubStart.version, versions: hubStart.versions }, "*", [channel.port2]);
    };
    if (document.readyState !== "complete") {
        window.addEventListener("load", () => {
            if (!olderHeard)
                offerOlder();
        }, { once: true });
    }
    const connectHub = () => new Promise((resolve) => {
        if (hubStart)
            resolve(openVirtual());
        else
            opening.push(resolve);
    });
    const onHubRestart = (listener) => {
        restarts.add(listener);
        return () => {
            restarts.delete(listener);
        };
    };
    const servers = {};
    for (const id of own.keys(__MISTY_APP_SERVERS__))
        servers[id] = Object.freeze({ ...__MISTY_APP_SERVERS__[id] });
    own.define(window, "misty", {
        value: Object.freeze({ connect: connectHub, onRestart: onHubRestart, servers: Object.freeze(servers) }),
        writable: false,
        configurable: false,
        enumerable: false,
    });
    const fileButtons = () => {
        let client = null;
        let connected = false;
        let nextCall = 1;
        const pending = new Map();
        const request = (method, params) => new Promise((resolve, reject) => {
            if (!client)
                return reject(new Error("Misty isn't connected."));
            const id = nextCall++;
            pending.set(id, { resolve: resolve, reject: reject });
            client.postMessage({ t: "req", id: id, method: method, params: params });
        });
        const use = (opened) => {
            pending.forEach((call) => call.reject(new Error("Misty restarted the app's connection.")));
            pending.clear();
            connected = false;
            client = opened.channel;
            client.onmessage = (event) => {
                const frame = event.data;
                if (!frame || frame.t !== "res")
                    return;
                const call = pending.get(frame.id);
                if (!call)
                    return;
                pending.delete(frame.id);
                if (frame.ok)
                    call.resolve(frame.result);
                else
                    call.reject(new Error(frame.error && frame.error.message ? frame.error.message : "Misty refused."));
            };
            const protocol = typeof opened.version === "number" ? opened.version : 1;
            request("hello", { sdk: "bridge", protocol: protocol }).then(() => {
                connected = true;
            }, () => { });
        };
        connectHub().then(use);
        onHubRestart(use);
        const originalInputClick = HTMLInputElement.prototype.click;
        HTMLInputElement.prototype.click = function () {
            const input = this;
            if (input.type !== "file" || !connected)
                return originalInputClick.apply(input, arguments);
            const accept = (input.accept || "").split(",").map((kind) => kind.trim()).filter(Boolean);
            request("files.pick", { accept: accept, multiple: input.multiple })
                .then((refs) => {
                if (!refs || refs.length === 0) {
                    input.dispatchEvent(new Event("cancel", { bubbles: true }));
                    return null;
                }
                return Promise.all(refs.map((ref) => request("files.download", { file_id: ref.id }).then((got) => new File([got.data], got.file.name, { type: got.file.mime }))));
            })
                .then((files) => {
                if (!files)
                    return;
                const transfer = new DataTransfer();
                files.forEach((file) => transfer.items.add(file));
                input.files = transfer.files;
                input.dispatchEvent(new Event("input", { bubbles: true }));
                input.dispatchEvent(new Event("change", { bubbles: true }));
            })
                .catch(() => {
                input.dispatchEvent(new Event("cancel", { bubbles: true }));
            });
        };
        const originalAnchorClick = HTMLAnchorElement.prototype.click;
        HTMLAnchorElement.prototype.click = function () {
            const link = this;
            const saves = connected && link.hasAttribute("download") && /^(blob|data):/.test(link.href);
            if (!saves)
                return originalAnchorClick.apply(link, arguments);
            const name = link.getAttribute("download") || "download";
            own.fetch(link.href)
                .then((response) => response.blob())
                .then((blob) => blob.arrayBuffer().then((data) => request("files.save", { name: name, mime: blob.type || "application/octet-stream", data: data })))
                .catch(() => {
                originalAnchorClick.call(link);
            });
        };
    };
    if (__MISTY_APP_FILE_BUTTONS__)
        fileButtons();
    const started = new Map();
    const closePort = (port) => {
        port.onmessage = null;
        port.close();
    };
    const listenOn = (lane, port) => {
        port.onmessage = (event) => queueOut(lane, event.data);
    };
    const stop = (lane) => {
        const port = ports.get(lane);
        started.delete(lane);
        if (!port)
            return;
        ports.delete(lane);
        closePort(port);
    };
    const start = (lane, message) => {
        if (typeof lane !== "string" || !message || typeof message !== "object")
            return;
        stop(lane);
        const channel = new own.Channel();
        ports.set(lane, channel.port1);
        started.set(lane, message);
        listenOn(lane, channel.port1);
        if (lane === screenLane)
            return attachScreen(channel.port2);
        if (lane === sdkLane)
            return attachHub(channel.port2, message);
        own.post(Object.assign({}, message, { type: lane }), "*", [channel.port2]);
    };
    const unreachable = (lane, wire, error) => {
        const message = "Misty's message didn't reach the app: " + (error && error.message ? error.message : String(error));
        if (!wire || typeof wire.id !== "number")
            return own.warn(message);
        if (lane === sdkLane && wire.t === "res")
            return deliverLocal(lane, { t: "res", id: wire.id, ok: false, error: { code: "internal", message: message } });
        if (lane === sdkLane && wire.t === "evt") {
            deliverLocal(lane, { t: "end", id: wire.id, error: { code: "internal", message: message } });
            return queueOut(lane, { t: "unsub", id: wire.id });
        }
        if (wire.t === "cmd")
            return queueOut(lane, { t: "cmd-res", id: wire.id, ok: false, error: message });
        own.warn(message);
    };
    const take = async (message) => {
        if (!message || typeof message !== "object")
            return;
        if (typeof message.json === "string") {
            let parsed;
            try {
                parsed = own.parse(new own.Decoder().decode(await load(message.json)));
            }
            catch (error) {
                return own.warn("Misty's message didn't reach the app: " + error.message);
            }
            return take(parsed);
        }
        if (message.start)
            return start(message.start.lane, message.start.message);
        if (typeof message.stop === "string")
            return stop(message.stop);
        if (!own.isArray(message.frames))
            return;
        for (let index = 0; index < message.frames.length; index++) {
            const entry = message.frames[index];
            if (!own.isArray(entry) || typeof entry[0] !== "string")
                continue;
            const lane = entry[0];
            if (!ports.has(lane)) {
                free(refsIn(entry[1], [], 0));
                continue;
            }
            try {
                deliverLocal(lane, await decode(entry[1], load));
            }
            catch (error) {
                free(refsIn(entry[1], [], 0));
                unreachable(lane, entry[1], error);
            }
        }
    };
    let incoming = Promise.resolve();
    own.define(window, "__mistyAppRelay", {
        value: (message) => {
            incoming = incoming.then(() => take(message)).catch(() => undefined);
        },
        writable: false,
        configurable: false,
        enumerable: false,
    });
    let shortcuts = new Map();
    const setShortcuts = (bindings) => {
        shortcuts = new Map((own.isArray(bindings) ? bindings : [])
            .filter((binding) => binding && typeof binding.shortcut === "string")
            .map((binding) => [binding.shortcut, Boolean(binding.allowInEditable)]));
    };
    setShortcuts(__MISTY_APP_SHORTCUTS__);
    own.define(window, "__MISTY_SET_SHORTCUTS__", { value: setShortcuts, writable: false, configurable: false, enumerable: false });
    const named = {
        Backquote: "Grave", Backslash: "Backslash", BracketLeft: "LeftBracket", BracketRight: "RightBracket",
        Comma: "Comma", Period: "Period", Equal: "Plus", Minus: "Minus", NumpadAdd: "Plus", NumpadSubtract: "Minus",
        ArrowLeft: "ArrowLeft", ArrowRight: "ArrowRight", ArrowUp: "ArrowUp", ArrowDown: "ArrowDown",
        PageUp: "PageUp", PageDown: "PageDown", Escape: "Escape", Esc: "Escape", Enter: "Enter", Tab: "Tab",
        Backspace: "Backspace",
    };
    const shortcutOf = (event) => {
        let key = event.code;
        if (/^Key[A-Z]$/i.test(key))
            key = key.slice(3).toUpperCase();
        else if (/^Digit[0-9]$/.test(key))
            key = key.slice(5);
        else
            key = named[key] || (event.key && event.key.length === 1 ? event.key.toUpperCase() : event.key);
        return [event.ctrlKey && "Ctrl", event.altKey && "Alt", event.shiftKey && key !== "Plus" && "Shift",
            event.metaKey && "Cmd", key].filter(Boolean).join("+");
    };
    window.addEventListener("keydown", (event) => {
        if (!event.isTrusted)
            return;
        const allowInEditable = shortcuts.get(shortcutOf(event));
        if (allowInEditable === undefined)
            return;
        const target = event.target;
        const editable = Boolean(target && target.closest &&
            target.closest('input, textarea, select, [contenteditable="true"], [role="textbox"]'));
        if (editable && !allowInEditable)
            return;
        send({ shortcut: {
                key: String(event.key), code: String(event.code), alt: event.altKey, ctrl: event.ctrlKey,
                meta: event.metaKey, shift: event.shiftKey, repeat: event.repeat, editable: editable,
            } });
        event.preventDefault();
        event.stopImmediatePropagation();
    }, true);
    window.addEventListener("pointerdown", (event) => {
        if (event.isTrusted)
            send({ focus: true });
    }, true);
    send({ open: true });
    const announce = () => send({ ready: true });
    if (document.readyState === "loading")
        document.addEventListener("DOMContentLoaded", announce, { once: true });
    else
        own.timeout(announce, 0);
})();
