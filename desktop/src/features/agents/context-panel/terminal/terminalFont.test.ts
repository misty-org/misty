import { afterEach, describe, expect, it, vi } from "vitest";

import { computedMonoFontStack } from "@/shared/lib/terminal/appearance";

describe("terminal font", () => {
  afterEach(() => vi.restoreAllMocks());

  it("prefers the computed --font-mono stack, trimmed", () => {
    vi.spyOn(window, "getComputedStyle").mockReturnValue({
      getPropertyValue: (name: string) =>
        name === "--font-mono" ? '  "Foo Bar", monospace  ' : "",
    } as unknown as CSSStyleDeclaration);
    expect(computedMonoFontStack()).toBe('"Foo Bar", monospace');
  });
});
