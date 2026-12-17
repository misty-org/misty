import { beforeEach, it, expect, vi } from "vitest";
import { questionPdfText } from "./question_pdf";

const worker = vi.hoisted(() => ({
  get: vi.fn(),
  destroy: vi.fn(),
  page: vi.fn(),
  cleanup: vi.fn(),
  chunks: ["First", "Second"],
}));
vi.mock("pdfjs-dist", () => ({ getDocument: worker.get, GlobalWorkerOptions: {} }));

beforeEach(() => {
  vi.resetAllMocks();
  worker.destroy.mockResolvedValue(undefined);
  worker.page.mockImplementation(async (index: number) => ({
    cleanup: worker.cleanup,
    streamTextContent: () =>
      new ReadableStream({
        start(controller) {
          controller.enqueue({
            items: [
              { str: worker.chunks[index - 1], hasEOL: true },
              { type: "beginMarkedContent" },
            ],
          });
          controller.close();
        },
      }),
  }));
  worker.get.mockImplementation(() => ({
    promise: Promise.resolve({ numPages: worker.chunks.length, getPage: worker.page }),
    destroy: worker.destroy,
  }));
});

it("uses the bundled byte-only worker, checks ownership and releases pages", async () => {
  const bytes = new ArrayBuffer(8);
  const verify = vi.fn();
  expect(await questionPdfText(bytes, 1024, verify)).toBe("First\n\nSecond");
  expect(worker.get).toHaveBeenCalledWith({
    data: new Uint8Array(bytes),
    isEvalSupported: false,
    useWorkerFetch: false,
    useSystemFonts: false,
    enableXfa: false,
    stopAtErrors: true,
  });
  expect(verify.mock.calls.length).toBeGreaterThan(3);
  expect(worker.cleanup).toHaveBeenCalledTimes(2);
  expect(worker.destroy).toHaveBeenCalledOnce();
});

it("stops extraction at the byte limit or an ownership change", async () => {
  await expect(questionPdfText(new ArrayBuffer(1), 3, vi.fn())).rejects.toThrow(/too much text/);
  expect(worker.page).toHaveBeenCalledOnce();
  const verify = vi
    .fn()
    .mockImplementationOnce(() => {})
    .mockImplementation(() => {
      throw Error("Session changed");
    });
  await expect(questionPdfText(new ArrayBuffer(1), 2048, verify)).rejects.toThrow(
    /Session changed/,
  );
  expect(worker.destroy).toHaveBeenCalledTimes(2);
});
