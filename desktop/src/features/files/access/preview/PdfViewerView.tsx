import type { PreviewErrorComponent } from "./previewTypes";
import { ChevronDown, ChevronUp, ListTree, MessageSquare } from "lucide-react";
import {
  Badge,
  IconButton,
  MenuItem,
  PaneLoading,
  Pressable,
  SearchField,
  Surface,
  Text,
  ZoomControl,
  uiPx,
} from "@misty-ui/desktop";
import pdfWorkerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";
import { useCallback, useEffect, useRef, useState } from "react";
import { Document, Page, pdfjs } from "react-pdf";
import "react-pdf/dist/Page/AnnotationLayer.css";
import "react-pdf/dist/Page/TextLayer.css";
import { readPdfOutline, type PdfOutlineItem } from "./pdfOutline";
import { PdfOutlinePane } from "./PdfOutlinePane";
import { PreviewCommentsPane } from "./PreviewCommentsPane";
import { usePreviewComments, type PreviewComment } from "./usePreviewComments";

pdfjs.GlobalWorkerOptions.workerSrc = pdfWorkerUrl;

const MAX_PAGE_WIDTH = 900;
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 3;
const ZOOM_STEP = 0.2;
const ZOOM_LEVELS = [0.5, 1, 1.5, 2, 3];

interface PdfPageComment extends PreviewComment {
  page: number;
}

export default function PdfViewerView({
  Error,
  url,
  name,
  compact = false,
}: {
  Error: PreviewErrorComponent;
  url: string;
  name: string;
  compact?: boolean;
}) {
  const scrollRef = useRef<HTMLDivElement>(null);
  const pageNodes = useRef(new Map<number, HTMLDivElement>());
  const pdfDocRef = useRef<pdfjs.PDFDocumentProxy | null>(null);
  const [baseWidth, setBaseWidth] = useState(0);
  const [numPages, setNumPages] = useState(0);
  const [currentPage, setCurrentPage] = useState(1);
  const [zoom, setZoom] = useState(1);
  const [loadError, setLoadError] = useState("");
  const [ratio, setRatio] = useState(11 / 8.5);
  const [near, setNear] = useState<ReadonlySet<number>>(() => new Set([1, 2]));
  const [outline, setOutline] = useState<PdfOutlineItem[]>([]);
  const [outlineOpen, setOutlineOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [findHits, setFindHits] = useState<number[]>([]);
  const [findIndex, setFindIndex] = useState(0);
  const [commentsOpen, setCommentsOpen] = useState(false);
  const comments = usePreviewComments<PdfPageComment>(
    `misty.pdf.comments:${name}:${url.slice(0, 120)}`,
  );

  useEffect(() => {
    const element = scrollRef.current;
    if (!element) return;
    const update = () =>
      setBaseWidth(Math.min(element.clientWidth - uiPx(compact ? 16 : 48), uiPx(MAX_PAGE_WIDTH)));
    update();
    const observer = new ResizeObserver(update);
    observer.observe(element);
    return () => observer.disconnect();
  }, [compact, outlineOpen, commentsOpen]);

  useEffect(() => {
    if (compact) return;
    const root = scrollRef.current;
    if (!root || numPages === 0) return;
    const observer = new IntersectionObserver(
      (entries) => {
        const mostVisible = entries
          .filter((entry) => entry.isIntersecting)
          .sort((a, b) => b.intersectionRatio - a.intersectionRatio)[0];
        const pageNumber = Number((mostVisible?.target as HTMLElement | undefined)?.dataset.page);
        if (pageNumber) setCurrentPage(pageNumber);
      },
      { root, threshold: [0.1, 0.5, 0.9] },
    );
    pageNodes.current.forEach((node) => observer.observe(node));
    return () => observer.disconnect();
  }, [compact, numPages, baseWidth, zoom]);

  useEffect(() => {
    if (compact) return;
    const root = scrollRef.current;
    if (!root || numPages === 0) return;
    const observer = new IntersectionObserver(
      (entries) =>
        setNear((now) => {
          const next = new Set(now);
          for (const entry of entries) {
            const pageNumber = Number((entry.target as HTMLElement).dataset.page);
            if (!pageNumber) continue;
            if (entry.isIntersecting) next.add(pageNumber);
            else next.delete(pageNumber);
          }
          return next.size === now.size && [...next].every((page) => now.has(page)) ? now : next;
        }),
      { root, rootMargin: "100% 0px" },
    );
    pageNodes.current.forEach((node) => observer.observe(node));
    return () => observer.disconnect();
  }, [compact, numPages]);

  const scrollToPage = useCallback((pageNumber: number) => {
    setNear((now) => new Set([...now, pageNumber]));
    setCurrentPage(pageNumber);
    requestAnimationFrame(() => {
      pageNodes.current.get(pageNumber)?.scrollIntoView({ behavior: "smooth", block: "start" });
    });
  }, []);

  useEffect(() => {
    const q = query.trim().toLowerCase();
    const doc = pdfDocRef.current;
    if (!q || !doc || compact) {
      setFindHits([]);
      setFindIndex(0);
      return;
    }
    let cancelled = false;
    void (async () => {
      const matchedPages: number[] = [];
      for (let p = 1; p <= doc.numPages; p++) {
        if (cancelled) return;
        try {
          const page = await doc.getPage(p);
          const content = await page.getTextContent();
          const text = content.items
            .map((item) => ("str" in item ? item.str : ""))
            .join(" ")
            .toLowerCase();
          if (text.includes(q)) matchedPages.push(p);
        } catch {
          // Ignore single-page text extraction errors.
        }
      }
      if (!cancelled) {
        setFindHits(matchedPages);
        setFindIndex(0);
        if (matchedPages[0]) scrollToPage(matchedPages[0]);
      }
    })();
    return () => {
      cancelled = true;
    };
  }, [compact, numPages, query, scrollToPage]);

  const jumpHit = (dir: 1 | -1) => {
    if (findHits.length === 0) return;
    const next = (findIndex + dir + findHits.length) % findHits.length;
    setFindIndex(next);
    scrollToPage(findHits[next]!);
  };

  const changeZoom = useCallback(
    (delta: number) =>
      setZoom((value) =>
        Math.min(MAX_ZOOM, Math.max(MIN_ZOOM, Math.round((value + delta) * 100) / 100)),
      ),
    [],
  );

  const registerPage = useCallback(
    (pageNumber: number) => (node: HTMLDivElement | null) => {
      if (node) pageNodes.current.set(pageNumber, node);
      else pageNodes.current.delete(pageNumber);
    },
    [],
  );

  const addComment = () =>
    comments.add((body) => ({
      id: `pc_${Date.now().toString(36)}`,
      page: currentPage,
      body,
      createdAt: Date.now(),
    }));

  const pageWidth = Math.round(baseWidth * zoom);

  return (
    <Surface tone="card" className="flex h-full w-full flex-col">
      {compact ? null : (
        <Surface
          tone="page"
          className="flex h-(--ui-header) flex-none items-center justify-between gap-2 border-b px-(--ui-header-inset)"
        >
          <div className="flex min-w-0 items-center gap-1.5">
            <IconButton
              label="Table of contents"
              aria-pressed={outlineOpen}
              onClick={() => setOutlineOpen((v) => !v)}
            >
              <ListTree />
            </IconButton>
            <Text full size="control" weight="medium" tone="default">
              {name}
            </Text>
          </div>
          <div className="flex flex-none items-center gap-2">
            <div className="w-40">
              <SearchField
                value={query}
                onChange={(e) => setQuery(e.target.value)}
                onClear={() => setQuery("")}
                placeholder="Find in PDF…"
                aria-label="Find in PDF"
              />
            </div>
            {query.trim() ? (
              <div className="flex items-center gap-0.5">
                <Text bare size="caption" tone="muted" className="tabular-nums">
                  {findHits.length ? `${findIndex + 1}/${findHits.length}` : "0"}
                </Text>
                <IconButton label="Previous match" onClick={() => jumpHit(-1)}>
                  <ChevronUp />
                </IconButton>
                <IconButton label="Next match" onClick={() => jumpHit(1)}>
                  <ChevronDown />
                </IconButton>
              </div>
            ) : null}
            <Text bare size="meta" tone="muted" className="tabular-nums">
              {numPages ? `Page ${currentPage} of ${numPages}` : "—"}
            </Text>
            <ZoomControl
              value={`${Math.round(zoom * 100)}%`}
              canZoomOut={zoom > MIN_ZOOM}
              canZoomIn={zoom < MAX_ZOOM}
              onZoomOut={() => changeZoom(-ZOOM_STEP)}
              onZoomIn={() => changeZoom(ZOOM_STEP)}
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
              label="PDF comments"
              aria-pressed={commentsOpen}
              onClick={() => setCommentsOpen((v) => !v)}
            >
              <MessageSquare />
            </IconButton>
          </div>
        </Surface>
      )}

      <div className="flex min-h-0 flex-1 overflow-hidden">
        {!compact && outlineOpen ? (
          <PdfOutlinePane outline={outline} onOpenPage={scrollToPage} />
        ) : null}

        <div
          ref={scrollRef}
          className={
            compact
              ? "flex min-h-0 flex-1 flex-col items-center overflow-auto p-2"
              : "flex min-h-0 flex-1 flex-col items-center gap-4 overflow-auto p-6"
          }
          aria-label={`PDF reader for ${name}`}
        >
          {loadError ? (
            <Error error={loadError} scope="files:pdf-viewer" title="PDF could not be opened" />
          ) : (
            <Document
              file={url}
              onLoadSuccess={(pdf) => {
                pdfDocRef.current = pdf;
                setLoadError("");
                setNumPages(pdf.numPages);
                if (!compact) {
                  void readPdfOutline(pdf)
                    .then(setOutline)
                    .catch(() => setOutline([]));
                }
              }}
              onLoadError={(error) =>
                setLoadError(
                  error instanceof Error ? error.message : "This PDF could not be opened.",
                )
              }
              loading={<PaneLoading label="Loading the PDF viewer" what="the PDF viewer" inline />}
            >
              {pageWidth <= 0
                ? null
                : compact
                  ? numPages > 0 && (
                      <Page
                        pageNumber={1}
                        width={pageWidth}
                        className="overflow-hidden rounded-md"
                        renderTextLayer={false}
                        renderAnnotationLayer={false}
                      />
                    )
                  : Array.from({ length: numPages }, (_, index) => (
                      <div
                        key={index}
                        ref={registerPage(index + 1)}
                        data-page={index + 1}
                        style={
                          near.has(index + 1)
                            ? undefined
                            : { width: pageWidth, height: Math.round(pageWidth * ratio) }
                        }
                      >
                        {near.has(index + 1) ? (
                          <Page
                            pageNumber={index + 1}
                            width={pageWidth}
                            className="mb-4 overflow-hidden rounded-md"
                            renderTextLayer
                            renderAnnotationLayer
                            onLoadSuccess={
                              index === 0
                                ? (page) =>
                                    page.originalWidth > 0 &&
                                    setRatio(page.originalHeight / page.originalWidth)
                                : undefined
                            }
                          />
                        ) : null}
                      </div>
                    ))}
            </Document>
          )}
        </div>

        {!compact && commentsOpen ? (
          <PreviewCommentsPane
            comments={comments}
            empty="No comments on this PDF yet."
            placeholder={`Comment on page ${currentPage}…`}
            badge={(item) => (
              <Pressable onClick={() => scrollToPage(item.page)}>
                <Badge tone={item.resolved ? "green" : "blue"}>Page {item.page}</Badge>
              </Pressable>
            )}
            onAdd={addComment}
          />
        ) : null}
      </div>
    </Surface>
  );
}
