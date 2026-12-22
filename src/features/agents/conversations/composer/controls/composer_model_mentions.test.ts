// Adapted from T3 Code packages/client-runtime/src/composerModelMentions.test.ts at 3230a8a3.
// MIT, Copyright (c) 2026 T3 Tools Inc. See NOTICE.
import { describe, expect, it, vi } from "vitest";

import { collectComposerModelMentions } from "./composer_model_mentions";

describe("collectComposerModelMentions", () => {
  it.each([
    ["(model:codex/gpt-6.1).", ["codex/gpt-6.1"]],
    ["(model:codex/GPT-6.1-Sol[1m]).", ["codex/GPT-6.1-Sol[1m]"]],
    ["[model:codex/gpt-5.4](https://example.com)", ["codex/gpt-5.4"]],
    ["(model:codex/gpt-5.4)(fast)", ["codex/gpt-5.4"]],
    ["(model:codex/gpt-5.4)[1]", ["codex/gpt-5.4"]],
  ])("bounds the reference in %s", (text, expected) => {
    const { mentions, rescans } = (() => {
      const split = vi.spyOn(String.prototype, "split");
      const mentions = collectComposerModelMentions(text);
      const rescans = split.mock.calls.length;
      split.mockRestore();
      return { mentions, rescans };
    })();
    expect(mentions.map(({ instanceId, model }) => `${instanceId}/${model}`)).toEqual(expected);
    expect(rescans).toBeLessThanOrEqual(expected.length * 4);
  });
});
