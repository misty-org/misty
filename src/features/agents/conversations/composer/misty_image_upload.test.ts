import { afterEach, beforeEach, expect, it, vi } from "vitest";

const saved = vi.hoisted(() => [] as Array<Record<string, unknown>>);
const deleted = vi.hoisted(() => vi.fn(async () => undefined));
const extract = vi.hoisted(() => vi.fn(async () => "Word text"));

vi.mock("./local_attachments", () => ({
  dataUrl: (_bytes: ArrayBuffer, type: string) => `data:${type};base64,`,
  saveLocalAttachment: vi.fn(async (row: Record<string, unknown>) => {
    saved.push(row);
  }),
  deleteLocalAttachment: deleted,
}));
vi.mock("./misty_document_text", () => ({ extractMistyDocumentText: extract }));

import { deleteMistyImage, uploadMistyImage } from "./misty_image_attachments";

const docx = "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
let blobSizes: number[];
let context: CanvasRenderingContext2D | null;

class FakeImage {
  naturalWidth = 3200;
  naturalHeight = 1600;
  decoding = "";
  src = "";
  decode() {
    return Promise.resolve();
  }
}

beforeEach(() => {
  saved.length = 0;
  deleted.mockClear();
  blobSizes = [1000];
  context = {
    fillRect: vi.fn(),
    drawImage: vi.fn(),
    fillStyle: "",
  } as unknown as CanvasRenderingContext2D;
  vi.stubGlobal("Image", FakeImage);
  URL.createObjectURL = vi.fn(() => "blob:preview");
  URL.revokeObjectURL = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
    () => context as never,
  );
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation(function (callback) {
    const size = blobSizes.length > 1 ? blobSizes.shift()! : blobSizes[0]!;
    callback(size < 0 ? null : new Blob([new Uint8Array(size)], { type: "image/jpeg" }));
  });
});

afterEach(() => {
  vi.unstubAllGlobals();
});

it("keeps a picture with a smaller copy made for the model", async () => {
  const progress: number[] = [];
  const file = new File([new Uint8Array(20)], "photo.png", { type: "image/png" });
  const attachment = await uploadMistyImage(file, { onProgress: (value) => progress.push(value) });
  expect(attachment).toMatchObject({
    name: "photo.png",
    mimeType: "image/png",
    width: 3200,
    height: 1600,
    previewUrl: "blob:preview",
    state: "ready",
    progress: 1,
  });
  expect(progress).toEqual([0.5, 1]);
  expect(saved[0]).toMatchObject({
    name: "photo.png",
    mime_type: "image/jpeg",
    width: 1600,
    height: 800,
    original_mime_type: "image/png",
    byte_size: 20,
  });
  expect(String(saved[0]!.content_hash)).toMatch(/^[0-9a-f]{64}$/);
});

it("lowers the quality until the picture fits, and refuses one that never does", async () => {
  blobSizes = [2_000_000, 2_000_000, 900];
  const file = new File([new Uint8Array(5)], "big.jpg", { type: "image/jpeg" });
  await uploadMistyImage(file, {});
  expect(HTMLCanvasElement.prototype.toBlob).toHaveBeenCalledTimes(3);
  blobSizes = [2_000_000];
  await expect(uploadMistyImage(file, {})).rejects.toThrow("big.jpg could not be reduced");
});

it("says so when the picture can't be drawn or converted", async () => {
  const file = new File([new Uint8Array(5)], "a.webp", { type: "image/webp" });
  context = null;
  await expect(uploadMistyImage(file, {})).rejects.toThrow("could not prepare that image");
  context = { fillRect: vi.fn(), drawImage: vi.fn() } as unknown as CanvasRenderingContext2D;
  blobSizes = [-1];
  await expect(uploadMistyImage(file, {})).rejects.toThrow("Image conversion failed.");
});

it("keeps a PDF as it is", async () => {
  const file = new File(["%PDF"], "doc.pdf", { type: "application/pdf" });
  const attachment = await uploadMistyImage(file, {});
  expect(attachment).toMatchObject({ width: 1, height: 1, mimeType: "application/pdf" });
  expect(saved[0]).toMatchObject({ mime_type: "application/pdf" });
});

it("sends a text document's words, and a Word document's extracted text", async () => {
  await uploadMistyImage(new File(["hello"], "notes.md", { type: "text/markdown" }), {});
  expect(saved[0]).toMatchObject({ mime_type: "text/plain" });
  await uploadMistyImage(new File(["zip"], "letter.docx", { type: docx }), {});
  expect(extract).toHaveBeenCalled();
  expect(saved[1]).toMatchObject({ mime_type: "text/plain", original_mime_type: docx });
});

it("refuses a document with no words or too many", async () => {
  await expect(
    uploadMistyImage(new File(["   "], "blank.txt", { type: "text/plain" }), {}),
  ).rejects.toThrow("no readable text");
  const long = "a".repeat(1024 * 1024 + 1);
  await expect(
    uploadMistyImage(new File([long], "long.txt", { type: "text/plain" }), {}),
  ).rejects.toThrow("more than 1 MB of text");
});

it("lets go of the preview and the stored copy when removed, but not a draft's", async () => {
  await deleteMistyImage({ id: "attachment_1", previewUrl: "blob:x" } as never);
  expect(URL.revokeObjectURL).toHaveBeenCalledWith("blob:x");
  expect(deleted).toHaveBeenCalledTimes(1);
  await deleteMistyImage({ id: "draft-1", previewUrl: "data:x" } as never);
  expect(deleted).toHaveBeenCalledTimes(1);
});
