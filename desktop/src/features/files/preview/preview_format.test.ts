import JSZip from "jszip";
import { describe, expect, it } from "vitest";
import { extractDocumentText } from "./preview_document";
import {
  documentXmlFile,
  friendlyType,
  naturalPathSort,
  previewKind,
  rtfToText,
  sourceExtension,
  xmlToText,
} from "./preview_format";

describe("preview kinds", () => {
  it("reads a file's kind from its name or type", () => {
    expect(previewKind("a.png", "")).toBe("image");
    expect(previewKind("a", "image/webp")).toBe("image");
    expect(previewKind("a.mov", "")).toBe("video");
    expect(previewKind("a.flac", "")).toBe("audio");
    expect(previewKind("a", "application/pdf")).toBe("pdf");
    expect(previewKind("a.rs", "")).toBe("text");
    expect(previewKind("a.docx", "")).toBe("document");
    expect(previewKind("a.zip", "")).toBe("document");
    expect(previewKind("a.bin", "application/octet-stream")).toBe("other");
  });

  it("names a file's type for people", () => {
    expect(friendlyType("png")).toBe("PNG image");
    expect(friendlyType("x", "video/mp4")).toBe("X video");
    expect(friendlyType("mp3")).toBe("MP3 audio");
    expect(friendlyType("pdf")).toBe("PDF document");
    expect(friendlyType("md")).toBe("MD text");
    expect(friendlyType("zip")).toBe("ZIP archive");
    expect(friendlyType("qq")).toBe("QQ file");
    expect(friendlyType("", "text/plain")).toBe("text/plain");
    expect(friendlyType("")).toBe("File");
  });

  it("reads the extension a source carries or its name's", () => {
    expect(sourceExtension({ path: "", name: "A.TXT" })).toBe("txt");
    expect(sourceExtension({ path: "", name: "a", extension: ".Md" })).toBe("md");
  });
});

describe("document text", () => {
  it("picks the parts of an office file that hold its text", () => {
    expect(documentXmlFile("pptx", "ppt/slides/slide2.xml")).toBe(true);
    expect(documentXmlFile("pptx", "ppt/notes.xml")).toBe(false);
    expect(documentXmlFile("xlsx", "xl/sharedStrings.xml")).toBe(true);
    expect(documentXmlFile("xlsx", "xl/worksheets/sheet3.xml")).toBe(true);
    expect(documentXmlFile("epub", "OEBPS/ch1.xhtml")).toBe(true);
    expect(documentXmlFile("odt", "content.xml")).toBe(true);
    expect(documentXmlFile("odt", "styles.xml")).toBe(false);
  });

  it("turns markup into plain text, keeping paragraphs and decoding entities", () => {
    expect(
      xmlToText(
        "<w:p>Tom &amp; Jerry&#33;</w:p><w:p>A&#x41;&nbsp;&bogus;&#xD800;</w:p><tr><td>1</td><td>2</td></tr>",
      ),
    ).toBe("Tom & Jerry!\nAA\u00a0&bogus;&#xD800;\n1 2");
    expect(rtfToText("{\\rtf1\\ansi Hello\\par World\\'e9}")).toBe("Hello\n World");
    expect(["b10", "b2", "a"].sort(naturalPathSort)).toEqual(["a", "b2", "b10"]);
  });

  it("extracts text from zipped office files in slide order", async () => {
    const zip = new JSZip();
    zip.file("ppt/slides/slide10.xml", "<a:p>Ten</a:p>");
    zip.file("ppt/slides/slide2.xml", "<a:p>Two</a:p>");
    zip.file("ppt/slides/slide3.xml", "<a:p></a:p>");
    zip.file("docProps/app.xml", "<x>skip</x>");
    const bytes = await zip.generateAsync({ type: "uint8array" });
    expect(await extractDocumentText("pptx", bytes)).toBe("Two\n\nTen");
  });

  it("lists what a zip archive holds", async () => {
    const zip = new JSZip();
    zip.file("b10.txt", "x");
    zip.file("b2.txt", "x");
    zip.file("docs/a.md", "x");
    zip.file("__MACOSX/._b2.txt", "x");
    const bytes = await zip.generateAsync({ type: "uint8array" });
    expect(await extractDocumentText("zip", bytes)).toBe("b2.txt\nb10.txt\ndocs/\ndocs/a.md");
    const empty = await new JSZip().generateAsync({ type: "uint8array" });
    expect(await extractDocumentText("zip", empty)).toBe("This archive is empty.");
  });

  it("reads rich text and points old Office files elsewhere", async () => {
    expect(await extractDocumentText("rtf", new TextEncoder().encode("{\\rtf1 Hi}"))).toBe("Hi");
    expect(await extractDocumentText("doc", new Uint8Array())).toMatch(/legacy Office file/);
  });
});
