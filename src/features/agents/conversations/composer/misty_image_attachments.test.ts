import { describe, expect, it } from "vitest";
import { maxMistyImageBytes, validateMistyImage, modelImageSize } from "./misty_image_attachments";

describe("Misty image validation", () => {
  it("accepts JPEG, PNG, and WebP and rejects unsupported formats", () => {
    for (const type of ["image/jpeg", "image/png", "image/webp"]) {
      expect(() =>
        validateMistyImage(new File(["ok"], `image.${type.slice(6)}`, { type })),
      ).not.toThrow();
    }
    expect(() => validateMistyImage(new File(["no"], "image.gif", { type: "image/gif" }))).toThrow(
      "must be an image, PDF, Word",
    );
  });

  it("rejects files larger than 10 MB", () => {
    const file = new File([new Uint8Array(maxMistyImageBytes + 1)], "large.png", {
      type: "image/png",
    });
    expect(() => validateMistyImage(file)).toThrow("larger than 10 MB");
  });
});
it("uses the selected maximum edge without enlarging, changing aspect ratio or exposing originals", () => {
  const large = { width: 3600, height: 1800 };
  expect(modelImageSize(large, "misty")).toEqual({ width: 1600, height: 800 });
  expect(modelImageSize(large, "t3")).toEqual({ width: 2000, height: 1000 });
  expect(modelImageSize(large, "original")).toEqual(large);
  expect(modelImageSize({ width: 360, height: 640 }, "t3")).toEqual({ width: 360, height: 640 });
  expect(() => modelImageSize({ width: 6000, height: 4000 }, "original")).toThrow("16 megapixels");
});
