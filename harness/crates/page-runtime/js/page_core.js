// Misty agent page runtime, part 1 of 4: state, roles, names and refs.
//
// Runs in Misty's own WKContentWorld on macOS, so page scripts cannot see or
// patch it; the DOM is shared. Elsewhere it runs in the page world. Role and
// accessible-name rules follow WAI-ARIA and accname in simplified form, the
// way Playwright's aria snapshot does (Apache-2.0, design only; no code copied).
((P) => {
    P.state ??= { documentId: "", refs: new Map(), ids: new WeakMap(), next: 1, semantic: null, readSemantic: null, document: null };
    const S = P.state;
    if (S.document && S.document !== document) {
        // A document swap (rare in one world) invalidates every ref.
        S.documentId = "";
        S.refs = new Map();
        S.ids = new WeakMap();
        S.next = 1;
        S.semantic = null;
    }
    S.document = document;
    const clip = (value, limit) => {
        const text = String(value ?? "").replace(/\s+/g, " ").trim();
        return text.length > limit ? text.slice(0, limit - 1) + "…" : text;
    };
    P.clip = clip;
    /** Like clip, for documents and tables: keeps line breaks, so rows and paragraphs survive. */
    P.clipText = (value, limit) => {
        const text = String(value ?? "").replace(/\r\n?/g, "\n").replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
        return text.length > limit ? text.slice(0, limit - 1) + "…" : text;
    };
    const implicitInputRole = (el) => {
        const type = (el.getAttribute("type") || "text").toLowerCase();
        if (["button", "submit", "reset", "image"].includes(type))
            return "button";
        if (type === "checkbox")
            return el.getAttribute("role") === "switch" ? "switch" : "checkbox";
        if (type === "radio")
            return "radio";
        if (type === "range")
            return "slider";
        if (type === "number")
            return "spinbutton";
        if (type === "search")
            return el.hasAttribute("list") ? "combobox" : "searchbox";
        if (type === "hidden")
            return "";
        if (type === "file")
            return "button";
        if (["email", "tel", "text", "url", "password", ""].includes(type))
            return el.hasAttribute("list") ? "combobox" : "textbox";
        return "textbox"; // date, time, color and the rest take typed values
    };
    const ownRole = (el) => {
        const explicit = (el.getAttribute("role") || "").trim().split(/\s+/)[0].toLowerCase();
        if (explicit && explicit !== "none" && explicit !== "presentation")
            return explicit;
        if (explicit === "none" || explicit === "presentation")
            return "";
        const tag = el.tagName.toLowerCase();
        switch (tag) {
            case "a":
            case "area": return el.hasAttribute("href") ? "link" : "";
            case "button": return "button";
            case "input": return implicitInputRole(el);
            case "textarea": return "textbox";
            case "select": return el.multiple || Number(el.getAttribute("size")) > 1 ? "listbox" : "combobox";
            case "option": return "option";
            case "img": return el.getAttribute("alt") === "" ? "" : "img";
            case "h1":
            case "h2":
            case "h3":
            case "h4":
            case "h5":
            case "h6": return "heading";
            case "ul":
            case "ol":
            case "menu": return "list";
            case "li": return "listitem";
            case "nav": return "navigation";
            case "main": return "main";
            case "aside": return "complementary";
            case "form": return "form";
            case "table": return "table";
            case "tr": return "row";
            case "td": return "cell";
            case "th": return el.getAttribute("scope") === "row" ? "rowheader" : "columnheader";
            case "dialog": return "dialog";
            case "fieldset": return "group";
            case "summary": return "button";
            case "progress": return "progressbar";
            case "meter": return "meter";
            case "iframe":
            case "frame": return "iframe";
            case "article": return "article";
            case "section": return el.hasAttribute("aria-label") || el.hasAttribute("aria-labelledby") ? "region" : "";
            case "label": return "";
            default: return el.isContentEditable && el.getAttribute("contenteditable") !== null ? "textbox" : "";
        }
    };
    const NO_ROLE = new Set(["generic", "none", "presentation"]);
    P.role = (el) => {
        if (!P.aria?.role)
            return ownRole(el);
        try {
            const role = P.aria.role(el);
            if (role && !NO_ROLE.has(role))
                return role;
            return el.isContentEditable && el.getAttribute("contenteditable") !== null ? "textbox" : "";
        }
        catch {
            return ownRole(el);
        }
    };
    P.interactiveRoles = new Set(["link", "button", "checkbox", "radio", "switch", "textbox", "searchbox", "combobox",
        "listbox", "option", "menuitem", "menuitemcheckbox", "menuitemradio", "tab", "slider", "spinbutton", "treeitem", "gridcell", "columnheader"]);
    // Roles whose accessible name comes from their content.
    const nameFromContent = new Set(["button", "link", "checkbox", "radio", "switch", "option", "menuitem", "menuitemcheckbox",
        "menuitemradio", "tab", "heading", "cell", "gridcell", "columnheader", "rowheader", "treeitem", "tooltip", "row", "clickable"]);
    // Controls that act on their own when they sit inside a link or card.
    const OWN_CONTROLS = "button,input:not([type=hidden]),select,textarea,[role=button],[role=checkbox],[role=switch],[role=menuitem],[role=tab],[role=combobox]";
    const textOf = (node, budget = 400) => {
        // innerText respects CSS; fall back to textContent where layout is absent.
        const value = node.innerText ?? node.textContent ?? "";
        return clip(value, budget);
    };
    const labelFor = (el) => {
        const doc = el.ownerDocument;
        const parts = [];
        if (el.id) {
            for (const label of doc.querySelectorAll("label[for]"))
                if (label.htmlFor === el.id)
                    parts.push(textOf(label, 200));
        }
        const wrapping = el.closest("label");
        if (wrapping) {
            // The wrapping label's own words, without the control's value.
            const copy = wrapping.cloneNode(true);
            for (const control of copy.querySelectorAll("input,select,textarea"))
                control.remove();
            parts.push(clip(copy.textContent, 200));
        }
        return parts.filter(Boolean).join(" ");
    };
    P.name = (el, role = P.role(el)) => {
        const inner = (role === "link" || role === "clickable") && el.querySelector(OWN_CONTROLS);
        if (P.aria?.name && !inner) {
            try {
                const name = P.aria.name(el, false);
                if (name && name.trim())
                    return clip(name, 160);
            }
            catch { }
        }
        return ownName(el, role);
    };
    const ownName = (el, role) => {
        const doc = el.ownerDocument;
        const labelledby = (el.getAttribute("aria-labelledby") || "").split(/\s+/).filter(Boolean)
            .map((id) => doc.getElementById(id)).filter(Boolean).map((node) => textOf(node, 200)).join(" ");
        if (labelledby.trim())
            return clip(labelledby, 160);
        const aria = el.getAttribute("aria-label");
        if (aria && aria.trim())
            return clip(aria, 160);
        const tag = el.tagName.toLowerCase();
        if (tag === "input" || tag === "select" || tag === "textarea") {
            const type = (el.getAttribute("type") || "").toLowerCase();
            if (["button", "submit", "reset"].includes(type))
                return clip(el.value || (type === "submit" ? "Submit" : type === "reset" ? "Reset" : ""), 160);
            if (type === "image")
                return clip(el.getAttribute("alt") || "Submit", 160);
            if (type === "file")
                return clip(labelFor(el) || `Choose file (${el.getAttribute("accept") || "any file"})`, 160);
            const label = labelFor(el);
            if (label)
                return clip(label, 160);
            return clip(el.getAttribute("title") || el.getAttribute("placeholder") || el.getAttribute("name") || "", 160);
        }
        if (tag === "img" || tag === "area")
            return clip(el.getAttribute("alt") || el.getAttribute("title") || "", 160);
        if (tag === "iframe" || tag === "frame")
            return clip(el.getAttribute("title") || el.getAttribute("name") || "", 160);
        if (tag === "fieldset")
            return clip(el.querySelector(":scope > legend")?.textContent || "", 160);
        if (tag === "table")
            return clip(el.querySelector(":scope > caption")?.textContent || "", 160);
        if (nameFromContent.has(role) || tag === "summary") {
            // A link or clickable card holding controls of its own (page_tree.js lists them under it):
            // its name is its own words, not theirs, so a product link doesn't read "… Add to cart".
            const inner = (role === "link" || role === "clickable") && el.querySelector(OWN_CONTROLS);
            let text = textOf(el, 160);
            if (inner) {
                const copy = el.cloneNode(true);
                for (const control of copy.querySelectorAll(OWN_CONTROLS))
                    control.remove();
                text = clip(copy.textContent, 160) || text;
            }
            if (text)
                return text;
            const image = el.querySelector("img[alt],svg[aria-label],[role=img][aria-label]");
            if (image)
                return clip(image.getAttribute("alt") || image.getAttribute("aria-label"), 160);
        }
        return clip(el.getAttribute("title") || "", 160);
    };
    /** Hidden from people and assistive technology: never listed or acted on. */
    P.hiddenSelf = (el) => {
        if (el.hidden || el.inert || el.getAttribute("aria-hidden") === "true")
            return true;
        const tag = el.tagName;
        if (tag === "SCRIPT" || tag === "STYLE" || tag === "NOSCRIPT" || tag === "TEMPLATE" || tag === "HEAD" || tag === "META" || tag === "LINK")
            return true;
        if (tag === "INPUT" && (el.getAttribute("type") || "").toLowerCase() === "hidden")
            return true;
        const style = el.ownerDocument.defaultView.getComputedStyle(el);
        if (style.display === "none")
            return true;
        // A layer drawn behind the page (a negative z-index, such as an app's loading placeholder
        // under its frame) is hidden when something else covers its center.
        if (Number.parseInt(style.zIndex, 10) < 0 && style.position !== "static") {
            const box = el.getBoundingClientRect();
            const x = box.left + box.width / 2;
            const y = box.top + box.height / 2;
            const view = el.ownerDocument.defaultView;
            if (box.width > 0 && box.height > 0 && x >= 0 && y >= 0 && x < view.innerWidth && y < view.innerHeight) {
                const top = el.ownerDocument.elementFromPoint(x, y);
                if (top && top !== el && !el.contains(top))
                    return true;
            }
        }
        return false;
    };
    P.invisible = (el) => {
        const style = el.ownerDocument.defaultView.getComputedStyle(el);
        return style.visibility === "hidden" || style.visibility === "collapse";
    };
    P.hidden = (el) => {
        for (let node = el; node; node = node.parentElement || node.getRootNode?.().host || node.ownerDocument?.defaultView?.frameElement) {
            if (node.nodeType !== 1)
                break;
            if (P.hiddenSelf(node))
                return true;
        }
        return P.invisible(el);
    };
    P.secret = (el) => {
        const tag = el.tagName;
        if (tag !== "INPUT" && tag !== "TEXTAREA")
            return "";
        const type = (el.getAttribute("type") || "").toLowerCase();
        const auto = (el.getAttribute("autocomplete") || "").toLowerCase();
        if (type === "password" || /current-password|new-password/.test(auto))
            return "password";
        if (/one-time-code/.test(auto))
            return "one-time code";
        if (/cc-number|cc-csc|cc-exp/.test(auto) || /^(card|cc)[-_ ]?(number|num|cvc|cvv|csc)$/i.test(el.getAttribute("name") || ""))
            return "payment card";
        return "";
    };
    P.fingerprint = (el) => JSON.stringify([el.tagName, P.role(el), P.name(el).slice(0, 80), el.getAttribute("type") || "", el.getAttribute("href") || ""]);
    /** The chain of frame elements from the top document down to el's document. */
    P.frameChain = (el) => {
        const chain = [];
        for (let view = el.ownerDocument.defaultView; view && view !== view.parent; view = view.parent) {
            let frame;
            try {
                frame = view.frameElement;
            }
            catch {
                frame = null;
            }
            if (!frame)
                break;
            chain.unshift([frame, frame.contentDocument]);
        }
        return chain;
    };
    P.register = (el) => {
        let id = S.ids.get(el);
        if (!id) {
            id = `e${S.next++}`;
            S.ids.set(el, id);
        }
        S.refs.set(id, { el, frames: P.frameChain(el), fp: P.fingerprint(el) });
        return id;
    };
    P.semanticChanged = () => {
        if (!S.readSemantic)
            return false;
        try {
            return JSON.stringify(S.readSemantic()) !== S.semantic;
        }
        catch {
            return true;
        }
    };
    const stale = (error) => ({ ok: false, errorCode: "browser_snapshot_stale", attempted: false, error });
    /** Resolves a ref to its live element, or explains why it is stale. */
    P.resolve = (documentId, ref) => {
        if (!S.documentId || documentId !== S.documentId)
            return stale("The page changed since its snapshot. Take a new snapshot.");
        if (P.semanticChanged())
            return stale("The account or reviewed content changed. Take a new snapshot before acting.");
        if (ref === undefined || ref === null || ref === "")
            return { ok: true, el: null };
        if (typeof ref !== "string" || !/^e\d{1,7}$/.test(ref))
            return { ok: false, attempted: false, error: "Use a ref such as e12 from the latest snapshot." };
        const record = S.refs.get(ref);
        if (!record)
            return stale(`Ref ${ref} is not in the latest snapshot. Take a new snapshot.`);
        const { el, frames, fp } = record;
        const current = el.isConnected && frames.every(([frame, doc]) => frame.isConnected && frame.contentDocument === doc);
        if (!current || P.fingerprint(el) !== fp) {
            S.refs.delete(ref);
            return stale(`The control ${ref} changed or is gone. Take a new snapshot.`);
        }
        // Sites hide file inputs behind their own upload buttons; those stay usable.
        const fileInput = el.tagName === "INPUT" && el.type === "file";
        if (!fileInput && P.hidden(el))
            return { ok: false, attempted: false, errorCode: "browser_target_hidden", error: `The control ${ref} is hidden now.` };
        return { ok: true, el };
    };
    /**
     * A ref-free description of el that survives page reloads, for replaying a
     * workflow: its role, its name and which of the same-named controls it is.
     */
    P.locatorOf = (el) => {
        if (!el)
            return null;
        const role = P.role(el) || "clickable";
        const name = P.name(el, role);
        let index = 0;
        for (const record of S.refs.values()) {
            const other = record.el;
            if (other === el || !other.isConnected)
                continue;
            if ((P.role(other) || "clickable") === role && P.name(other) === name &&
                (other.compareDocumentPosition(el) & 4))
                index++;
        }
        return { role, name: P.clip(name, 200), index };
    };
    P.describe = (el) => {
        if (!el || el.nodeType !== 1)
            return "";
        const role = P.role(el) || el.tagName.toLowerCase();
        const name = P.name(el);
        return name ? `${role} "${clip(name, 60)}"` : role;
    };
})(globalThis.__mistyAgentPageV1 ??= {});
