export interface ParsedSlide {
  number: number;
  title: string;
  paragraphs: string[];
  images: string[];
}

/** A presentation's text and pictures. The caller revokes the pictures' object URLs. */
export async function parsePptxSlides(bytes: Uint8Array): Promise<ParsedSlide[]> {
  const JSZip = (await import("jszip")).default;
  const zip = await JSZip.loadAsync(bytes);
  const slidePaths = Object.keys(zip.files)
    .filter((p) => /^ppt\/slides\/slide\d+\.xml$/i.test(p))
    .sort((a, b) => {
      const na = Number(a.match(/slide(\d+)/i)?.[1] ?? 0);
      const nb = Number(b.match(/slide(\d+)/i)?.[1] ?? 0);
      return na - nb;
    });

  const mediaUrlCache = new Map<string, string>();
  const parser = new DOMParser();
  const slides: ParsedSlide[] = [];

  for (let i = 0; i < slidePaths.length; i++) {
    const path = slidePaths[i]!;
    const xml = await zip.files[path]!.async("text");
    const doc = parser.parseFromString(xml, "application/xml");
    const paragraphs: string[] = [];
    for (const p of doc.getElementsByTagName("a:p")) {
      const text = [...p.getElementsByTagName("a:t")]
        .map((n) => n.textContent ?? "")
        .join("")
        .trim();
      if (text) paragraphs.push(text);
    }

    const relsPath = path.replace("ppt/slides/", "ppt/slides/_rels/") + ".rels";
    const images: string[] = [];
    const relsFile = zip.files[relsPath];
    if (relsFile) {
      const relsXml = await relsFile.async("text");
      const relDoc = parser.parseFromString(relsXml, "application/xml");
      for (const rel of relDoc.getElementsByTagName("Relationship")) {
        const target = rel.getAttribute("Target") ?? "";
        if (!/media\//i.test(target)) continue;
        const normalized = `ppt/${target.replace(/^(\.\.\/)+/, "")}`;
        const mediaEntry = zip.files[normalized];
        if (!mediaEntry) continue;
        let objectUrl = mediaUrlCache.get(normalized);
        if (!objectUrl) {
          const blob = await mediaEntry.async("blob");
          objectUrl = URL.createObjectURL(blob);
          mediaUrlCache.set(normalized, objectUrl);
        }
        images.push(objectUrl);
      }
    }

    const title = paragraphs[0] ?? `Slide ${i + 1}`;
    slides.push({
      number: i + 1,
      title,
      paragraphs: paragraphs.slice(1),
      images,
    });
  }
  return slides;
}
