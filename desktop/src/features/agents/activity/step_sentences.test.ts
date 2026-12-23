import { describe, expect, it } from "vitest";
import { offsetLabel } from "./step_sentences";

describe("step sentences", () => {
  it("formats elapsed offsets", () => {
    expect(offsetLabel(65_000, 0)).toBe("1:05");
    expect(offsetLabel(3_665_000, 0)).toBe("1:01:05");
  });
});
