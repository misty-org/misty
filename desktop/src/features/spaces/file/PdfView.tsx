import { useEffect, useRef, useState } from "react";
import type { PDFDocumentProxy } from "pdfjs-dist";
import { PaneLoading } from "@misty-ui/desktop";
import { artifactsAPI } from "@/features/spaces/api/artifacts";
import type { Artifact } from "@/features/spaces/artifacts/artifactTypes";

const MOST_WIDTH = 960;

/** One page of a PDF, drawn once it is near the window. */
function PdfPage({ pdf, number, width }: { pdf: PDFDocumentProxy; number: number; width: number }) {
  const canvas = useRef<HTMLCanvasElement>(null);
  const [near, setNear] = useState(false);
  const [ratio, setRatio] = useState(1.414);
  useEffect(() => {
    const element = canvas.current;
    if (!element) return;
    const watch = new IntersectionObserver(([entry]) => entry?.isIntersecting && setNear(true), {
      rootMargin: "1200px 0px",
    });
    watch.observe(element);
    return () => watch.disconnect();
  }, []);
  useEffect(() => {
    if (!near || !width) return;
    let live = true;
    let stop: (() => void) | undefined;
    void (async () => {
      const page = await pdf.getPage(number);
      const element = canvas.current;
      if (!live || !element) return;
      const size = page.getViewport({ scale: 1 });
      const viewport = page.getViewport({
        scale: (width / size.width) * Math.min(window.devicePixelRatio || 1, 2),
      });
      setRatio(size.height / size.width);
      element.width = Math.round(viewport.width);
      element.height = Math.round(viewport.height);
      const context = element.getContext("2d");
      if (!context) return;
      const drawing = page.render({ canvasContext: context, viewport });
      stop = () => drawing.cancel();
      await drawing.promise;
    })().catch(() => undefined);
    return () => {
      live = false;
      stop?.();
    };
  }, [near, pdf, number, width]);
  return (
    <canvas
      ref={canvas}
      role="img"
      aria-label={`Page ${number}`}
      className="block rounded-sm bg-white shadow-sm"
      style={{ width, height: width * ratio }}
    />
  );
}

/** A PDF, page under page. */
export function PdfView({ artifact }: { artifact: Artifact }) {
  const [pdf, setPdf] = useState<PDFDocumentProxy | null>(null);
  const [failed, setFailed] = useState(false);
  const [round, setRound] = useState(0);
  const [width, setWidth] = useState(0);
  const column = useRef<HTMLDivElement>(null);
  const { space_id: spaceId, id, current_version: version } = artifact;
  useEffect(() => {
    let live = true;
    let opened: PDFDocumentProxy | null = null;
    setFailed(false);
    void (async () => {
      const [pdfjs, worker, blob] = await Promise.all([
        import("pdfjs-dist"),
        import("pdfjs-dist/build/pdf.worker.min.mjs?url"),
        artifactsAPI.content(spaceId, id, version),
      ]);
      pdfjs.GlobalWorkerOptions.workerSrc ||= worker.default;
      opened = await pdfjs.getDocument({ data: new Uint8Array(await blob.arrayBuffer()) }).promise;
      if (live) setPdf(opened);
      else void opened.destroy();
    })().catch(() => live && setFailed(true));
    return () => {
      live = false;
      void opened?.destroy();
    };
  }, [spaceId, id, version, round]);
  useEffect(() => {
    const element = column.current;
    if (!element) return;
    const watch = new ResizeObserver(([entry]) => {
      if (entry) setWidth(Math.round(Math.min(entry.contentRect.width, MOST_WIDTH)));
    });
    watch.observe(element);
    return () => watch.disconnect();
  }, []);
  return (
    <div className="h-full overflow-y-auto p-6">
      <div ref={column} className="flex min-h-full flex-col items-center gap-4">
        {pdf ? (
          Array.from({ length: pdf.numPages }, (_, index) => (
            <PdfPage key={index} pdf={pdf} number={index + 1} width={width} />
          ))
        ) : (
          <PaneLoading
            label="Opening the PDF"
            what="the PDF"
            error={failed ? "The PDF couldn't open." : null}
            onRetry={() => setRound((value) => value + 1)}
          />
        )}
      </div>
    </div>
  );
}
