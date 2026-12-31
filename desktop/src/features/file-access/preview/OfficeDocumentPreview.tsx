import { useEffect, useMemo, useRef, useState } from "react";
import { ChevronDown, ChevronUp, MessageSquare } from "lucide-react";
import {
  Badge,
  IconButton,
  MenuItem,
  PaneLoading,
  SearchField,
  Surface,
  Text,
  ZoomControl,
} from "@misty-ui/desktop";
import { highlightDocxMatches, sanitizeDocxHtml } from "./docxHtml";
import { parsePptxSlides, type ParsedSlide } from "./pptxSlides";
import { PreviewCommentsPane } from "./PreviewCommentsPane";
import { usePreviewComments, type PreviewComment } from "./usePreviewComments";

interface OfficeComment extends PreviewComment {
  anchor: string;
}

const ZOOM_LEVELS = [0.75, 1, 1.25, 1.5, 2];

export function OfficeDocumentPreview({
  extension,
  name,
  url,
  readBytes,
  compact = false,
}: {
  extension: "docx" | "pptx";
  name: string;
  url: string;
  readBytes(url: string): Promise<Uint8Array>;
  compact?: boolean;
}) {
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [docxHtml, setDocxHtml] = useState("");
  const [slides, setSlides] = useState<ParsedSlide[]>([]);
  const [activeSlide, setActiveSlide] = useState(1);
  const [zoom, setZoom] = useState(1);
  const [query, setQuery] = useState("");
  const [matchIndex, setMatchIndex] = useState(0);
  const [commentsOpen, setCommentsOpen] = useState(false);
  const comments = usePreviewComments<OfficeComment>(
    `misty.office.comments:${name}:${url.slice(0, 120)}`,
  );
  const contentRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let active = true;
    const blobUrls: string[] = [];
    setLoading(true);
    setError(null);
    void readBytes(url)
      .then(async (bytes) => {
        if (!active) return;
        if (extension === "docx") {
          const mammoth = (await import("mammoth")).default;
          const result = await mammoth.convertToHtml({
            arrayBuffer: bytes.buffer.slice(
              bytes.byteOffset,
              bytes.byteOffset + bytes.byteLength,
            ) as ArrayBuffer,
          });
          if (active) setDocxHtml(sanitizeDocxHtml(result.value));
        } else {
          const parsed = await parsePptxSlides(bytes);
          for (const slide of parsed) blobUrls.push(...slide.images);
          if (active) {
            setSlides(parsed);
            setActiveSlide(1);
          }
        }
      })
      .catch((cause) => {
        if (active) setError(cause instanceof Error ? cause.message : String(cause));
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
      for (const blobUrl of blobUrls) URL.revokeObjectURL(blobUrl);
    };
  }, [extension, readBytes, url]);

  const docxSearch = useMemo(() => {
    if (extension !== "docx") return { html: docxHtml, count: 0 };
    return highlightDocxMatches(docxHtml, query);
  }, [docxHtml, extension, query]);

  const matchSlides = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q || extension !== "pptx") return [];
    return slides
      .filter((s) => `${s.title}\n${s.paragraphs.join("\n")}`.toLowerCase().includes(q))
      .map((s) => s.number);
  }, [extension, query, slides]);

  const totalMatches = extension === "pptx" ? matchSlides.length : docxSearch.count;

  useEffect(() => {
    if (extension !== "docx" || docxSearch.count === 0) return;
    const container = contentRef.current;
    if (!container) return;
    const marks = container.querySelectorAll<HTMLElement>("mark[data-match-idx]");
    for (const mark of marks) {
      const idx = Number(mark.getAttribute("data-match-idx"));
      mark.classList.toggle("ring-1", idx === matchIndex);
      mark.classList.toggle("ring-tone-amber", idx === matchIndex);
    }
    const active = container.querySelector<HTMLElement>(`mark[data-match-idx="${matchIndex}"]`);
    active?.scrollIntoView({ behavior: "smooth", block: "center" });
  }, [docxSearch.count, docxSearch.html, extension, matchIndex]);

  const jumpMatch = (dir: 1 | -1) => {
    if (totalMatches === 0) return;
    const next = (matchIndex + dir + totalMatches) % totalMatches;
    setMatchIndex(next);
    if (extension === "pptx") {
      const slideNum = matchSlides[next]!;
      setActiveSlide(slideNum);
      contentRef.current
        ?.querySelector(`[data-slide="${slideNum}"]`)
        ?.scrollIntoView({ behavior: "smooth", block: "center" });
    } else {
      contentRef.current
        ?.querySelector(`mark[data-match-idx="${next}"]`)
        ?.scrollIntoView({ behavior: "smooth", block: "center" });
    }
  };

  const addComment = () =>
    comments.add((body) => ({
      id: `oc_${Date.now().toString(36)}`,
      anchor: extension === "pptx" ? `Slide ${activeSlide}` : "Document",
      body,
      createdAt: Date.now(),
    }));

  const highlightedDocx = docxSearch.html;

  if (loading) return <PaneLoading label={`Rendering ${extension.toUpperCase()}`} />;
  if (error) {
    return (
      <div className="p-6">
        <Text size="meta" className="text-tone-red" wrap>
          Couldn’t render {name}: {error}
        </Text>
      </div>
    );
  }

  return (
    <Surface tone="card" className="flex h-full w-full flex-col">
      {!compact ? (
        <Surface
          tone="page"
          className="flex h-(--ui-header) flex-none items-center justify-between gap-2 border-b px-(--ui-header-inset)"
        >
          <div className="flex min-w-0 items-center gap-2">
            <Text size="control" weight="medium">
              {name}
            </Text>
            <Badge>{extension.toUpperCase()}</Badge>
          </div>
          <div className="flex items-center gap-1.5">
            <div className="w-44">
              <SearchField
                value={query}
                onChange={(e) => {
                  setQuery(e.target.value);
                  setMatchIndex(0);
                }}
                onClear={() => {
                  setQuery("");
                  setMatchIndex(0);
                }}
                placeholder="Find…"
                aria-label={`Find in ${name}`}
              />
            </div>
            {query.trim() ? (
              <div className="flex items-center gap-0.5">
                <Text size="caption" tone="muted" className="tabular-nums">
                  {totalMatches ? `${matchIndex + 1}/${totalMatches}` : "0"}
                </Text>
                <IconButton label="Previous match" onClick={() => jumpMatch(-1)}>
                  <ChevronUp />
                </IconButton>
                <IconButton label="Next match" onClick={() => jumpMatch(1)}>
                  <ChevronDown />
                </IconButton>
              </div>
            ) : null}
            <ZoomControl
              value={`${Math.round(zoom * 100)}%`}
              canZoomOut={zoom > 0.5}
              canZoomIn={zoom < 2}
              onZoomOut={() => setZoom((z) => Math.max(0.5, Math.round((z - 0.15) * 100) / 100))}
              onZoomIn={() => setZoom((z) => Math.min(2, Math.round((z + 0.15) * 100) / 100))}
            >
              {ZOOM_LEVELS.map((level) => (
                <MenuItem
                  key={level}
                  label={`${Math.round(level * 100)}%`}
                  onSelect={() => setZoom(level)}
                />
              ))}
            </ZoomControl>
            <IconButton
              label="Document comments"
              aria-pressed={commentsOpen}
              onClick={() => setCommentsOpen((v) => !v)}
            >
              <MessageSquare />
            </IconButton>
          </div>
        </Surface>
      ) : null}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        <div
          ref={contentRef}
          className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col items-center overflow-auto p-6"
        >
          {extension === "docx" ? (
            <article
              style={{
                width: `${Math.round(760 * zoom)}px`,
                fontSize: `${Math.round(14 * zoom)}px`,
              }}
              className="max-w-full rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-pane px-10 py-10 leading-relaxed text-[var(--workbench-foreground)] shadow-sm [&_h1]:mb-4 [&_h1]:text-display [&_h1]:font-semibold [&_h2]:mt-6 [&_h2]:mb-2 [&_h2]:text-title [&_h2]:font-semibold [&_h3]:mt-4 [&_h3]:mb-1.5 [&_h3]:text-page [&_h3]:font-medium [&_img]:my-3 [&_img]:max-w-full [&_ol]:mb-3 [&_ol]:list-decimal [&_ol]:pl-6 [&_p]:mb-3 [&_table]:my-4 [&_table]:w-full [&_table]:border-collapse [&_td]:border [&_td]:border-[var(--workbench-divider)] [&_td]:px-2 [&_td]:py-1 [&_th]:border [&_th]:border-[var(--workbench-divider)] [&_th]:bg-row-hover [&_th]:px-2 [&_th]:py-1 [&_ul]:mb-3 [&_ul]:list-disc [&_ul]:pl-6"
              dangerouslySetInnerHTML={{
                __html: highlightedDocx || "<p>This Word document has no readable content.</p>",
              }}
            />
          ) : slides.length === 0 ? (
            <Text size="meta" tone="muted">
              This presentation contains no slides.
            </Text>
          ) : (
            <div className="flex w-full flex-col items-center gap-6">
              {slides.map((slide) => (
                <section
                  key={slide.number}
                  data-slide={slide.number}
                  onClick={() => setActiveSlide(slide.number)}
                  style={{ width: `${Math.round(820 * zoom)}px` }}
                  className="flex aspect-video max-w-full flex-col justify-between rounded-[var(--radius-md)] border-[length:var(--hairline)] border-[var(--workbench-divider)] bg-pane p-8 shadow-sm"
                >
                  <div className="flex flex-col gap-3 overflow-auto">
                    <div className="flex items-start justify-between gap-2">
                      <Text size="title" weight="semibold" wrap>
                        {slide.title}
                      </Text>
                      <Badge>Slide {slide.number}</Badge>
                    </div>
                    {slide.paragraphs.length > 0 ? (
                      <Text
                        as="ul"
                        bare
                        size="control"
                        className="list-disc space-y-1.5 pl-5 leading-relaxed text-[var(--workbench-foreground)]"
                      >
                        {slide.paragraphs.map((line, idx) => (
                          <li key={idx}>{line}</li>
                        ))}
                      </Text>
                    ) : null}
                    {slide.images.length > 0 ? (
                      <div className="mt-2 flex flex-wrap gap-3">
                        {slide.images.map((src, idx) => (
                          <img
                            key={idx}
                            src={src}
                            alt={`Slide ${slide.number} figure ${idx + 1}`}
                            className="max-h-48 max-w-full rounded object-contain"
                          />
                        ))}
                      </div>
                    ) : null}
                  </div>
                </section>
              ))}
            </div>
          )}
        </div>

        {commentsOpen && !compact ? (
          <PreviewCommentsPane
            comments={comments}
            empty="No comments yet."
            placeholder={extension === "pptx" ? `Comment on Slide ${activeSlide}…` : "Add comment…"}
            badge={(item) => (
              <Badge tone={item.resolved ? "green" : undefined}>{item.anchor}</Badge>
            )}
            onAdd={addComment}
          />
        ) : null}
      </div>
    </Surface>
  );
}
