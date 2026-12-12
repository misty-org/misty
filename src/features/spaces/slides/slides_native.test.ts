import { describe, expect, it } from "vitest";
import {
  ANIMATION_LIST,
  PRESET_SHAPES,
  TRANSITION_LIST,
  isOfficeSlidesArtifact,
} from "./slides_native";

describe("slides_native", () => {
  it("detects Office presentation extensions", () => {
    expect(isOfficeSlidesArtifact("Deck.pptx")).toBe(true);
    expect(isOfficeSlidesArtifact("Deck.PPSX")).toBe(true);
    expect(isOfficeSlidesArtifact("Template.potx")).toBe(true);
    expect(isOfficeSlidesArtifact("Legacy.slides")).toBe(false);
    expect(isOfficeSlidesArtifact("Notes.docx")).toBe(false);
  });

  it("exposes transitions, animations, and preset shape categories", () => {
    expect(TRANSITION_LIST.length).toBeGreaterThanOrEqual(10);
    expect(ANIMATION_LIST.length).toBeGreaterThanOrEqual(10);
    expect(PRESET_SHAPES.length).toBeGreaterThanOrEqual(4);
  });
});
