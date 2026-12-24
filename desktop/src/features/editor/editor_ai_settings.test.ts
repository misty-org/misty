import { beforeEach, describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke: invokeMock }));

import {
  canSendToOpenRouter,
  DEFAULT_EDITOR_AI_SETTINGS,
  isSensitiveFilePath,
  openRouterComplete,
  useEditorAiSettings,
} from "./editor_ai_settings";
import cases from "../../../../packages/work/src/project/secret_file_cases.json";

beforeEach(() => invokeMock.mockReset());

describe("editor_ai_settings OpenRouter guards", () => {
  it("starts with autocomplete turned off", () => {
    expect(DEFAULT_EDITOR_AI_SETTINGS.autocompleteEnabled).toBe(false);
    expect(DEFAULT_EDITOR_AI_SETTINGS.inlineEditEnabled).toBe(true);
  });

  it.each(cases.secret)("never sends %s", (path) => {
    expect(isSensitiveFilePath(path)).toBe(true);
  });

  it.each(cases.ordinary)("may send %s", (path) => {
    expect(isSensitiveFilePath(path)).toBe(false);
  });

  it("never invokes OpenRouter unless a key is set, feature is on, and path is safe", async () => {
    expect(
      canSendToOpenRouter("autocomplete", true, "src/auth.ts", DEFAULT_EDITOR_AI_SETTINGS),
    ).toBe(false);
    expect(
      canSendToOpenRouter("inlineEdit", false, "src/auth.ts", DEFAULT_EDITOR_AI_SETTINGS),
    ).toBe(false);
    expect(canSendToOpenRouter("inlineEdit", true, ".env.local", DEFAULT_EDITOR_AI_SETTINGS)).toBe(
      false,
    );
    expect(canSendToOpenRouter("inlineEdit", true, "src/auth.ts", DEFAULT_EDITOR_AI_SETTINGS)).toBe(
      true,
    );

    await expect(
      openRouterComplete(
        {
          feature: "autocomplete",
          model: "qwen/qwen-2.5-coder-32b-instruct",
          filePath: "src/auth.ts",
          workspaceRoot: "/work",
          systemPrompt: "",
          userPrompt: "const x =",
        },
        true,
        DEFAULT_EDITOR_AI_SETTINGS,
      ),
    ).rejects.toThrow();
    expect(invokeMock).not.toHaveBeenCalled();

    await expect(
      openRouterComplete(
        {
          feature: "inlineEdit",
          model: "anthropic/claude-sonnet-4",
          filePath: ".env",
          workspaceRoot: "/work",
          systemPrompt: "",
          userPrompt: "SECRET=1",
        },
        true,
        DEFAULT_EDITOR_AI_SETTINGS,
      ),
    ).rejects.toThrow(/may hold secrets/);
    expect(invokeMock).not.toHaveBeenCalled();
  });

  it("closes the request when it is no longer wanted", async () => {
    const request = {
      feature: "inlineEdit" as const,
      model: "m",
      filePath: "src/a.ts",
      workspaceRoot: "/work",
      systemPrompt: "",
      userPrompt: "x",
    };
    const settings = useEditorAiSettings.getState().value;
    let answer: (value: unknown) => void = () => {};
    invokeMock.mockImplementation((command: string) =>
      command === "editor_openrouter_complete"
        ? new Promise((resolve) => (answer = resolve))
        : Promise.resolve(),
    );
    const controller = new AbortController();
    const reply = openRouterComplete(request, true, settings, controller.signal);
    const sent = invokeMock.mock.calls[0]![1].request;
    expect(sent).toMatchObject({ workspaceRoot: "/work", filePath: "src/a.ts" });
    controller.abort();
    expect(invokeMock).toHaveBeenLastCalledWith("editor_openrouter_cancel", {
      requestId: sent.requestId,
    });
    answer({ text: "late", model: "m", truncated: false });
    await expect(reply).rejects.toThrow();

    // Once it is aborted, nothing is sent at all.
    invokeMock.mockClear();
    await expect(openRouterComplete(request, true, settings, controller.signal)).rejects.toThrow();
    expect(invokeMock).not.toHaveBeenCalled();
  });
});
