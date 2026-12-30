import type { pdfjs } from "react-pdf";

export interface PdfOutlineItem {
  title: string;
  pageNumber: number | null;
  depth: number;
}

/** A PDF's own table of contents as one flat list, each item with the page it points to. */
export async function readPdfOutline(pdf: pdfjs.PDFDocumentProxy): Promise<PdfOutlineItem[]> {
  const rawOutline = await pdf.getOutline();
  if (!rawOutline?.length) return [];
  const flat: PdfOutlineItem[] = [];
  const walk = async (items: typeof rawOutline, depth: number): Promise<void> => {
    for (const item of items) {
      let pageNumber: number | null = null;
      try {
        const dest =
          typeof item.dest === "string" ? await pdf.getDestination(item.dest) : item.dest;
        if (Array.isArray(dest) && dest[0]) {
          const idx = await pdf.getPageIndex(dest[0]);
          pageNumber = idx + 1;
        }
      } catch {
        pageNumber = null;
      }
      flat.push({ title: item.title || "Section", pageNumber, depth });
      if (item.items?.length && flat.length < 300) await walk(item.items, depth + 1);
    }
  };
  await walk(rawOutline, 0);
  return flat;
}
