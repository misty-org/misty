import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { captureAttachmentFromDataUrl } from "./capture_attachment";

const big = `data:image/png;base64,${"A".repeat(1_400_000)}`;
const small = (bytes: number) => `data:image/jpeg;base64,${btoa("x".repeat(bytes))}`;

let loads: "load" | "error";
let shrinks: number[];
let qualities: number[];

beforeEach(() => {
  loads = "load";
  shrinks = [];
  qualities = [];
  Object.defineProperty(HTMLImageElement.prototype, "naturalWidth", {
    configurable: true,
    get: () => 4000,
  });
  Object.defineProperty(HTMLImageElement.prototype, "naturalHeight", {
    configurable: true,
    get: () => 2000,
  });
  Object.defineProperty(HTMLImageElement.prototype, "src", {
    configurable: true,
    set(this: HTMLImageElement) {
      queueMicrotask(() =>
        loads === "load" ? this.onload?.(new Event("load")) : this.onerror?.(new Event("error")),
      );
    },
  });
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockImplementation(
    () => ({ drawImage: () => undefined }) as never,
  );
});
afterEach(() => {
  delete (HTMLImageElement.prototype as unknown as Record<string, unknown>).naturalWidth;
  delete (HTMLImageElement.prototype as unknown as Record<string, unknown>).naturalHeight;
  delete (HTMLImageElement.prototype as unknown as Record<string, unknown>).src;
});

describe("captureAttachmentFromDataUrl", () => {
  it("keeps a capture that fits, naming it and hashing its bytes", async () => {
    const url = small(10);
    const attachment = await captureAttachmentFromDataUrl(url, 640, 480);
    expect(attachment).toMatchObject({
      mimeType: "image/jpeg",
      dataUrl: url,
      width: 640,
      height: 480,
    });
    expect(attachment.name).toMatch(/^Misty capture /);
    expect(attachment.contentHash).toMatch(/^[0-9a-f]{64}$/);
    const again = await captureAttachmentFromDataUrl(url, 640, 480);
    expect(again.contentHash).toBe(attachment.contentHash);
    expect(again.id).not.toBe(attachment.id);
  });

  it("shrinks a large capture until it fits", async () => {
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockImplementation(function (
      this: HTMLCanvasElement,
      _type?: string,
      quality?: number,
    ) {
      shrinks.push(this.width);
      qualities.push(quality ?? 0);
      return this.width < 1000 && (quality ?? 1) <= 0.6 ? small(100) : big;
    });
    const attachment = await captureAttachmentFromDataUrl(big, 4000, 2000);
    expect(attachment.width).toBeLessThan(1000);
    expect(attachment.width / attachment.height).toBeCloseTo(2, 1);
    expect(shrinks[0]).toBe(1100);
    expect(qualities.slice(0, 4)).toEqual([0.72, 0.6, 0.5, 0.42]);
  });

  it("gives up on a capture too detailed to shrink", async () => {
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue(big);
    await expect(captureAttachmentFromDataUrl(big, 4000, 2000)).rejects.toThrow(
      "That capture is too detailed to attach.",
    );
  });

  it("says when a capture can't be read", async () => {
    loads = "error";
    await expect(captureAttachmentFromDataUrl(big, 1, 1)).rejects.toThrow(
      "Misty could not read that capture.",
    );
  });

  it("says when the capture can't be drawn", async () => {
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue(null);
    await expect(captureAttachmentFromDataUrl(big, 1, 1)).rejects.toThrow(
      "Misty could not prepare that capture.",
    );
  });
});
