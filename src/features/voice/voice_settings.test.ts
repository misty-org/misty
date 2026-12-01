import { describe, expect, it } from "vitest";
import { voiceSettings } from "./voice_settings";

describe("voice settings", () => {
  it("has sensible defaults", () => {
    expect(voiceSettings(undefined)).toEqual({
      dictation: true,
      shortcut: "",
      handsFree: true,
      cleanup: true,
      style: "plain",
      language: "auto",
      secondLanguage: "none",
      dictionary: [],
      agentHandoff: true,
      captureSources: "mic-system",
      voice: "",
      hearingModel: "",
      speakingRate: 1,
    });
  });

  it("reads what was saved and drops what it doesn't know", () => {
    const settings = voiceSettings({
      voice: {
        dictation_enabled: false,
        dictation_style: "shouty",
        language: "",
        second_language: "fr",
        dictionary: " Misty \n\nAntigravity\n",
        capture_sources: "tab",
        speaking_voice: "qwen-ryan",
        speaking_rate: "2",
      },
    });
    expect(settings).toMatchObject({
      dictation: false,
      style: "plain",
      language: "auto",
      secondLanguage: "fr",
      dictionary: ["Misty", "Antigravity"],
      captureSources: "system",
      voice: "qwen-ryan",
      speakingRate: 1,
    });
    expect(
      voiceSettings({
        voice: { capture_sources: "mic-tab", speaking_rate: "1.5", dictation_style: "casual" },
      }),
    ).toMatchObject({
      captureSources: "mic-system",
      speakingRate: 1.5,
      style: "casual",
    });
    expect(voiceSettings({ voice: { capture_sources: "radio" } }).captureSources).toBe(
      "mic-system",
    );
    const many = Array.from({ length: 250 }, (_, index) => `term${index}`).join("\n");
    expect(voiceSettings({ voice: { dictionary: many } }).dictionary).toHaveLength(200);
  });
});
