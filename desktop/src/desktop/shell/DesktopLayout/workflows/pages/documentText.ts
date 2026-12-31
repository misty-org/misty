/** What fits in one message to the background program, in bytes. */
const mostText = 1_000_000;

async function pdfText(file: File): Promise<string> {
  const [{ getDocument, GlobalWorkerOptions }, worker] = await Promise.all([
    import("pdfjs-dist"),
    import("pdfjs-dist/build/pdf.worker.min.mjs?url"),
  ]);
  GlobalWorkerOptions.workerSrc = worker.default;
  const task = getDocument({ data: new Uint8Array(await file.arrayBuffer()) });
  try {
    const document = await task.promise;
    const pages: string[] = [];
    for (let number = 1; number <= document.numPages; number += 1) {
      const page = await document.getPage(number);
      const { items } = await page.getTextContent();
      pages.push(
        items.map((item) => ("str" in item ? item.str + (item.hasEOL ? "\n" : "") : "")).join(" "),
      );
    }
    return pages.join("\n\n");
  } finally {
    await task.destroy();
  }
}

/** The words of a file someone adds to a knowledge base. */
export async function documentText(file: File): Promise<string> {
  let text: string;
  if (/\.pdf$/i.test(file.name)) text = await pdfText(file);
  else if (/\.docx$/i.test(file.name)) {
    const mammoth = (await import("mammoth")).default;
    text = (await mammoth.extractRawText({ arrayBuffer: await file.arrayBuffer() })).value;
  } else {
    text = await file.text();
    if (text.includes("\u0000")) throw new Error(`${file.name} has no text Misty can read.`);
  }
  if (!text.trim()) throw new Error(`${file.name} has no text in it.`);
  if (new Blob([text]).size > mostText)
    throw new Error(`${file.name} is too long. Split it into parts.`);
  return text;
}
