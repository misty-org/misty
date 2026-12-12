import { beforeEach, describe, expect, it } from "vitest";
import { useCoreChoices } from "./home_choices";
import { defaultCoreModel, isFreeModel, llmOptions, modelOptionsFor } from "./home_options";

beforeEach(() => {
  useCoreChoices.setState({ models: {}, speech: {}, freeOnly: false });
});

describe("Core's model choices", () => {
  it("marks which models are free", () => {
    expect(isFreeModel("openrouter/free")).toBe(true);
    expect(isFreeModel("meta-llama/llama-3.3-70b-instruct:free")).toBe(true);
    expect(isFreeModel("anthropic/claude-sonnet-4")).toBe(false);
    expect(llmOptions.filter((option) => option.free).map((option) => option.value)).toEqual([
      "openrouter/free",
    ]);
  });

  it("offers only free models once the server says the account may use no others", () => {
    expect(modelOptionsFor(false, "openai/gpt-4o")).toBe(llmOptions);
    expect(modelOptionsFor(true, "openai/gpt-4o").every((option) => option.free)).toBe(true);
  });

  it("keeps each Space's choice on this device, not on the server", () => {
    useCoreChoices.getState().setModel("s1", "anthropic/claude-sonnet-4");
    useCoreChoices.getState().setSpeech("s1", "scribe_v3_live");
    expect(useCoreChoices.getState().models).toEqual({ s1: "anthropic/claude-sonnet-4" });
    expect(useCoreChoices.getState().speech).toEqual({ s1: "scribe_v3_live" });
    expect(JSON.parse(localStorage.getItem("misty:core-choices:v1") ?? "{}").state).toEqual({
      models: { s1: "anthropic/claude-sonnet-4" },
      speech: { s1: "scribe_v3_live" },
    });
  });

  it("moves a paid choice to a free model when the server refuses it", () => {
    useCoreChoices.getState().setModel("s1", "anthropic/claude-sonnet-4");
    useCoreChoices.getState().markFreeOnly("s1");
    expect(useCoreChoices.getState().freeOnly).toBe(true);
    expect(useCoreChoices.getState().models.s1).toBe(defaultCoreModel);
  });
});
