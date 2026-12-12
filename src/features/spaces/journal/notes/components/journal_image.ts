import { Image } from "@tiptap/extension-image";
import type { JournalImageLease } from "@/features/spaces/journal/journal_assets";

export function readImageTitle(title: unknown): { width: number | null; caption: string } {
  const text = typeof title === "string" ? title : "";
  const sized = /^w=(\d{2,5})(?:\s+([\s\S]*))?$/.exec(text);
  if (!sized) return { width: null, caption: text.trim() };
  return { width: Number(sized[1]), caption: (sized[2] ?? "").trim() };
}

export function imageTitle(width: number | null, caption: string): string | null {
  const words = caption.trim();
  if (width) return words ? `w=${width} ${words}` : `w=${width}`;
  return words || null;
}

export function journalImage(resolve: (reference: string) => Promise<JournalImageLease>) {
  return Image.extend({
    addNodeView() {
      return ({ node, getPos, editor }) => {
        const figure = document.createElement("figure");
        figure.className = "misty-image";
        const image = document.createElement("img");
        const caption = document.createElement("figcaption");
        const handle = document.createElement("span");
        handle.className = "misty-image-handle";
        handle.setAttribute("aria-hidden", "true");
        figure.append(image, handle, caption);
        let dragging = false;
        handle.addEventListener("pointerdown", (event) => {
          if (!editor.isEditable || event.button !== 0) return;
          event.preventDefault();
          event.stopPropagation();
          dragging = true;
          handle.setPointerCapture(event.pointerId);
          const startX = event.clientX;
          const startWidth = image.getBoundingClientRect().width;
          const most = editor.view.dom.clientWidth;
          let width = startWidth;
          const move = (moveEvent: PointerEvent) => {
            width = Math.round(
              Math.max(80, Math.min(most, startWidth + moveEvent.clientX - startX)),
            );
            image.setAttribute("width", String(width));
          };
          const up = () => {
            handle.removeEventListener("pointermove", move);
            handle.removeEventListener("pointerup", up);
            handle.removeEventListener("pointercancel", up);
            dragging = false;
            const at = typeof getPos === "function" ? getPos() : undefined;
            if (typeof at !== "number") return;
            const current = editor.state.doc.nodeAt(at);
            if (!current || current.type.name !== "image") return;
            editor.view.dispatch(
              editor.state.tr.setNodeMarkup(at, undefined, {
                ...current.attrs,
                width,
                height: null,
                title: imageTitle(width, readImageTitle(current.attrs.title).caption),
              }),
            );
          };
          handle.addEventListener("pointermove", move);
          handle.addEventListener("pointerup", up);
          handle.addEventListener("pointercancel", up);
        });
        let current = "",
          generation = 0,
          release: (() => void) | undefined;
        const update = (next: typeof node) => {
          if (next.type.name !== "image") return false;
          image.alt = typeof next.attrs.alt === "string" ? next.attrs.alt : "";
          const titled = readImageTitle(next.attrs.title);
          caption.textContent = titled.caption;
          caption.hidden = !titled.caption;
          for (const dimension of dragging ? [] : ["width", "height"]) {
            const value = Number(
              dimension === "width" && titled.width ? titled.width : next.attrs[dimension],
            );
            if (Number.isFinite(value) && value > 0 && value <= 16384)
              image.setAttribute(dimension, String(value));
            else image.removeAttribute(dimension);
          }
          const source = typeof next.attrs.src === "string" ? next.attrs.src : "";
          if (source === current) return true;
          current = source;
          const revision = ++generation;
          release?.();
          release = undefined;
          image.removeAttribute("src");
          image.dataset.loading = "true";
          delete image.dataset.error;
          void resolve(source)
            .then((lease) => {
              if (revision !== generation) {
                lease.release();
                return;
              }
              release = lease.release;
              image.src = lease.url;
              delete image.dataset.loading;
            })
            .catch(() => {
              if (revision === generation) {
                image.dataset.error = "true";
                delete image.dataset.loading;
              }
            });
          return true;
        };
        update(node);
        return {
          dom: figure,
          update,
          stopEvent: (event: Event) => event.target === handle,
          ignoreMutation: () => true,
          destroy() {
            generation++;
            release?.();
            release = undefined;
          },
        };
      };
    },
  }).configure({ allowBase64: false });
}
