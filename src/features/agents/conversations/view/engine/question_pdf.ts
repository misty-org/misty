// T3 Code apps/web/src/components/files/pdfDocument.ts and
// apps/server/src/provider/DocumentText.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Use the bundled worker on the selected bytes. No network source, forms,
// scripts, annotation actions, rendered images, storage or filesystem paths.
import { getDocument, GlobalWorkerOptions } from "pdfjs-dist";
import workerUrl from "pdfjs-dist/build/pdf.worker.min.mjs?url";

const invalid = "Choose a text PDF without password protection, or attach the text as a document.";
const tooLarge = "This PDF has too much text. Attach a smaller section.";

export async function questionPdfText(
  bytes: ArrayBuffer,
  limit: number,
  verify: () => void,
): Promise<string> {
  verify();
  GlobalWorkerOptions.workerSrc ||= workerUrl;
  const task = getDocument({
    data: new Uint8Array(bytes),
    useWorkerFetch: false,
    isEvalSupported: false,
    enableXfa: false,
    stopAtErrors: true,
    useSystemFonts: false,
  });
  const timer = setTimeout(() => void task.destroy().catch(() => undefined), 15000);
  try {
    const pdf = await task.promise;
    if (pdf.numPages > 100) throw Error(tooLarge);
    const encoder = new TextEncoder();
    let length = 0;
    let result = "";
    for (let pageNumber = 1; pageNumber <= pdf.numPages; pageNumber++) {
      verify();
      const page = await pdf.getPage(pageNumber);
      const stream = page.streamTextContent().getReader();
      try {
        while (true) {
          verify();
          const { done, value } = await stream.read();
          if (done) break;
          for (const item of value.items) {
            if (typeof item.str !== "string") continue;
            const part = item.str + (item.hasEOL ? "\n" : "");
            length += encoder.encode(part).byteLength;
            if (length > limit) throw Error(tooLarge);
            result += part;
          }
        }
      } finally {
        await stream.cancel().catch(() => undefined);
        page.cleanup();
      }
      if (++length > limit) throw Error(tooLarge);
      result += "\n";
    }
    verify();
    if (!result.trim()) throw Error(invalid);
    return result.trimEnd();
  } catch (error) {
    verify();
    throw Error(error instanceof Error && error.message === tooLarge ? tooLarge : invalid);
  } finally {
    clearTimeout(timer);
    await task.destroy().catch(() => undefined);
  }
}
