import { describe, expect, it } from "vitest";
import { isOfficeSlidesArtifact } from "./slides_native";

describe("slides_native", () => {
  it("detects Office presentation extensions", () => {
    expect(isOfficeSlidesArtifact("Deck.pptx")).toBe(true);
    expect(isOfficeSlidesArtifact("Deck.PPSX")).toBe(true);
    expect(isOfficeSlidesArtifact("Template.potx")).toBe(true);
    expect(isOfficeSlidesArtifact("Legacy.slides")).toBe(false);
    expect(isOfficeSlidesArtifact("Notes.docx")).toBe(false);
  });
});
