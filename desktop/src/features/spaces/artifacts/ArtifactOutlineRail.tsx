import { useState } from "react";
import { ListTree } from "lucide-react";
import { IconButton, Pressable, Surface, Text, cn } from "@misty-ui/desktop";

export interface DocumentHeading {
  id: string;
  level: 1 | 2 | 3;
  text: string;
  line: number;
}

export function extractTextHeadings(text: string, isHtml: boolean): DocumentHeading[] {
  if (!text) return [];
  const headings: DocumentHeading[] = [];
  if (isHtml) {
    const regex = /<h([1-3])\b[^>]*>([\s\S]*?)<\/h\1>/gi;
    let match: RegExpExecArray | null;
    while ((match = regex.exec(text)) !== null) {
      const level = Number(match[1]) as 1 | 2 | 3;
      const clean = match[2]!
        .replace(/<[^>]+>/g, " ")
        .replace(/\s+/g, " ")
        .trim();
      if (clean) {
        headings.push({
          id: `h-${headings.length}`,
          level,
          text: clean.slice(0, 120),
          line: text.slice(0, match.index).split("\n").length,
        });
      }
    }
    return headings;
  }
  const lines = text.split("\n");
  let inFence = false;
  for (let i = 0; i < lines.length; i++) {
    const line = lines[i]!;
    if (/^```|^~~~/.test(line.trim())) {
      inFence = !inFence;
      continue;
    }
    if (inFence) continue;
    const m = /^(#{1,3})\s+(.+)$/.exec(line.trim());
    if (m) {
      const level = m[1]!.length as 1 | 2 | 3;
      const clean = m[2]!.replace(/\s+#+\s*$/, "").trim();
      if (clean) {
        headings.push({
          id: `h-${headings.length}`,
          level,
          text: clean.slice(0, 120),
          line: i + 1,
        });
      }
    }
  }
  return headings;
}

/** The document's headings as marks at its left edge, clear of the scrollbar, for two or more. */
export function ArtifactOutlineRail({
  headings,
  text,
  isHtml,
  containerRef,
}: {
  headings: readonly DocumentHeading[];
  text: string;
  isHtml: boolean;
  containerRef: React.RefObject<HTMLElement | null>;
}) {
  const [expanded, setExpanded] = useState(false);
  const [activeId, setActiveId] = useState<string | null>(null);

  if (headings.length < 2) return null;

  const totalLines = Math.max(1, text.split("\n").length);

  const jumpTo = (heading: DocumentHeading) => {
    setActiveId(heading.id);
    // The open list covers the start of the lines, so it makes way for what was picked.
    setExpanded(false);
    const root = containerRef.current;
    if (!root) return;
    const ratio = Math.max(0, Math.min(1, (heading.line - 1) / totalLines));

    // Handle HTML iframe preview cleanly (sandboxed iframes restrict contentDocument access).
    const iframe = root.querySelector("iframe");
    if (iframe) {
      let scrolledFrame = false;
      try {
        const frameDoc = iframe.contentDocument;
        if (frameDoc) {
          const frameHeadings = [...frameDoc.querySelectorAll("h1, h2, h3")];
          const idx = headings.findIndex((h) => h.id === heading.id);
          const match =
            frameHeadings.find(
              (el) => (el.textContent ?? "").replace(/\s+/g, " ").trim() === heading.text,
            ) ?? (idx >= 0 ? frameHeadings[idx] : undefined);
          if (match) {
            match.scrollIntoView({ behavior: "smooth", block: "start" });
            scrolledFrame = true;
          } else if (frameDoc.documentElement) {
            const maxScroll = Math.max(
              0,
              frameDoc.documentElement.scrollHeight - iframe.clientHeight,
            );
            iframe.contentWindow?.scrollTo({ top: ratio * maxScroll, behavior: "smooth" });
            scrolledFrame = true;
          }
        }
      } catch {
        // Sandboxed cross-origin iframe cannot be scrolled directly via contentDocument.
      }
      if (scrolledFrame) return;
    }

    // Try an exact rendered heading element inside the container first.
    const renderedHeadings = [...root.querySelectorAll("h1, h2, h3")];
    const directHeading = renderedHeadings.find(
      (el) => (el.textContent ?? "").replace(/\s+/g, " ").trim() === heading.text,
    );
    if (directHeading) {
      directHeading.scrollIntoView({ behavior: "smooth", block: "start" });
      return;
    }

    // Fall back to proportional scroll in the nearest scrollable container.
    let scroller: HTMLElement | null = root;
    while (scroller && !/(auto|scroll)/.test(getComputedStyle(scroller).overflowY)) {
      scroller = scroller.parentElement;
    }
    if (scroller && scroller.scrollHeight > scroller.clientHeight) {
      scroller.scrollTo({
        top: Math.max(0, ratio * (scroller.scrollHeight - scroller.clientHeight)),
        behavior: "smooth",
      });
    } else if (iframe) {
      iframe.scrollIntoView({ behavior: "smooth", block: "nearest" });
    }
  };

  return (
    <div
      data-find-ignore=""
      className="pointer-events-none sticky top-3 z-20 h-0 w-full overflow-visible"
    >
      <aside
        aria-label="Document contents"
        className={cn(
          "pointer-events-none absolute left-0 flex flex-col items-start gap-1.5",
          isHtml ? "top-11" : "top-0",
        )}
      >
        <div className="pointer-events-auto">
          <IconButton
            label={expanded ? "Hide contents list" : "Show contents list"}
            aria-pressed={expanded}
            onClick={() => setExpanded((prev) => !prev)}
          >
            <ListTree />
          </IconButton>
        </div>
        {expanded ? (
          <Surface
            tone="card"
            edge="hairline"
            radius="md"
            className="pointer-events-auto max-h-[55vh] w-60 overflow-y-auto p-2 shadow-sm"
          >
            <Text size="caption" weight="semibold" tone="muted" className="px-2 pb-1">
              Contents
            </Text>
            <div className="flex flex-col gap-0.5">
              {headings.map((heading) => (
                <Pressable
                  key={heading.id}
                  wash="row"
                  selected={activeId === heading.id}
                  onClick={() => jumpTo(heading)}
                  className={cn(
                    "rounded px-2 py-1",
                    heading.level === 2 && "pl-4",
                    heading.level === 3 && "pl-6",
                  )}
                >
                  <Text
                    size="caption"
                    tone={
                      activeId === heading.id ? "bright" : heading.level === 3 ? "muted" : "default"
                    }
                    weight={activeId === heading.id ? "medium" : undefined}
                    full
                  >
                    {heading.text}
                  </Text>
                </Pressable>
              ))}
            </div>
          </Surface>
        ) : (
          <div
            className="pointer-events-auto flex flex-col items-start gap-1 rounded-md px-1 py-2 opacity-70 transition-opacity hover:opacity-100"
            onClick={() => setExpanded(true)}
          >
            {headings.slice(0, 28).map((heading) => (
              <Pressable
                key={heading.id}
                aria-label={heading.text}
                onClick={(event) => {
                  event.stopPropagation();
                  jumpTo(heading);
                }}
              >
                <Text
                  bare
                  tone={activeId === heading.id ? "bright" : "muted"}
                  className={cn(
                    "block h-1 rounded-full bg-current transition-opacity",
                    heading.level === 1 ? "w-5" : heading.level === 2 ? "w-3.5" : "w-2",
                    activeId !== heading.id && "opacity-50 hover:opacity-100",
                  )}
                />
              </Pressable>
            ))}
          </div>
        )}
      </aside>
    </div>
  );
}
