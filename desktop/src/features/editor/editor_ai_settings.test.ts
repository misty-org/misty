import { describe, expect, it, vi } from "vitest";

const invokeMock = vi.hoisted(() => vi.fn());
vi.mock("@/native/invoke", () => ({ invoke: invokeMock }));

import {
  canSendToOpenRouter,
  DEFAULT_EDITOR_AI_SETTINGS,
  isSensitiveFilePath,
  openRouterComplete,
} from "./editor_ai_settings";

describe("editor_ai_settings OpenRouter guards", () => {
  it("starts with autocomplete turned off", () => {
    expect(DEFAULT_EDITOR_AI_SETTINGS.autocompleteEnabled).toBe(false);
    expect(DEFAULT_EDITOR_AI_SETTINGS.inlineEditEnabled).toBe(true);
  });

  it("blocks .env, private keys, and credential files from being sent", () => {
    expect(isSensitiveFilePath(".env")).toBe(true);
    expect(isSensitiveFilePath("apps/api/.env.local")).toBe(true);
    expect(isSensitiveFilePath("certs/tls.pem")).toBe(true);
    expect(isSensitiveFilePath("/home/user/.ssh/id_ed25519")).toBe(true);
    expect(isSensitiveFilePath("src/auth.ts")).toBe(false);
  });

  it("never invokes OpenRouter unless a key is set, feature is on, and path is safe", async () => {
    expect(canSendToOpenRouter("autocomplete", true, "src/auth.ts", DEFAULT_EDITOR_AI_SETTINGS)).toBe(false);
    expect(canSendToOpenRouter("inlineEdit", false, "src/auth.ts", DEFAULT_EDITOR_AI_SETTINGS)).toBe(false);
    expect(canSendToOpenRouter("inlineEdit", true, ".env.local", DEFAULT_EDITOR_AI_SETTINGS)).toBe(false);
    expect(canSendToOpenRouter("inlineEdit", true, "src/auth.ts", DEFAULT_EDITOR_AI_SETTINGS)).toBe(true);

    await expect(
      openRouterComplete(
        {
          feature: "autocomplete",
          model: "qwen/qwen-2.5-coder-32b-instruct",
          filePath: "src/auth.ts",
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
          systemPrompt: "",
          userPrompt: "SECRET=1",
        },
        true,
        DEFAULT_EDITOR_AI_SETTINGS,
      ),
    ).rejects.toThrow(/Sensitive files/);
    expect(invokeMock).not.toHaveBeenCalled();
  });
});
