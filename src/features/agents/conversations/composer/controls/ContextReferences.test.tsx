import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, it, expect, vi } from "vitest";
import { MistyComposer } from "@/features/agents/conversations/composer/MistyComposer";
import { linkedThreadFor, linkedThreadLink } from "@/shared/lib/linked_thread_route";
import {
  composerContextRecords,
  encodeContextFragment,
  matchesContextFragment,
  CONTEXT_MIME,
  withoutReference,
} from "./context_references";

afterEach(cleanup);
it("round trips only complete, displayed references and removes the requested occurrence", async () => {
  const target = await linkedThreadFor("me", { spaceId: "s", channelId: "c", threadId: "a" });
  const text =
    "Check Thread “Release” (" +
    linkedThreadLink(target) +
    ") with model:codex/gpt-5 Project “Project” (APP) https://github.com/org/repo/pull/42 @src/app.ts and model:codex/gpt-5";
  const records = composerContextRecords(text);
  expect(records.map((item) => item.kind)).toEqual([
    "thread",
    "model",
    "project",
    "pull",
    "mention",
    "model",
  ]);
  expect(records[1].contextId).toBe(records[5].contextId);
  const expected = withoutReference(text, records[1]);
  expect(expected).toContain("with Project");
  expect(expected.endsWith("model:codex/gpt-5")).toBe(true);
  const raw = encodeContextFragment(text, "scope")!;
  expect(matchesContextFragment(raw, text, "scope")).toBe(true);
  expect(matchesContextFragment(raw, text, "changed")).toBe(false);
  expect(matchesContextFragment(raw, text.replace("Release", "Edited"), "scope")).toBe(false);
  expect(matchesContextFragment(raw.replace("Release", "Hidden"), text, "scope")).toBe(false);
  expect(matchesContextFragment("x".repeat(65537), text, "scope")).toBe(false);
});
it("never attaches metadata for credentials, hidden content, path traversal, or credentialed URLs", () => {
  expect(encodeContextFragment("api_key=FAKE model:codex/one", "scope")).toBeNull();
  expect(
    composerContextRecords(
      "model:codex/https://hidden @../private https://github.com/repo/a/pull/3?key=secret",
    ),
  ).toEqual([]);
  expect(composerContextRecords("Thread “X” (misty://linked/not-valid)")).toEqual([]);
});
it("copies plain text plus scoped metadata and never opens a thread or sends a message", () => {
  const value = "Compare model:codex/one";
  const props = {
    referenceScope: "scope",
    value,
    onChange: vi.fn(),
    onSubmit: vi.fn(),
    onError: vi.fn(),
  };
  const view = render(<MistyComposer {...props} />);
  const area = screen.getByLabelText("Message") as HTMLTextAreaElement;
  fireEvent.click(screen.getByRole("button", { name: "Remove Model reference codex/one" }));
  expect(props.onChange).toHaveBeenCalledWith("Compare ");
  area.setSelectionRange(8, value.length);
  const clip = new Map<string, string>();
  const clipboardData = {
    setData: (key: string, text: string) => clip.set(key, text),
    getData: (key: string) => clip.get(key) || "",
    files: [],
  };
  fireEvent.copy(area, { clipboardData });
  expect(clip.get("text/plain")).toBe("model:codex/one");
  expect(clip.get(CONTEXT_MIME)).toContain('"kind":"model"');
  area.setSelectionRange(0, value.length);
  fireEvent.paste(area, { clipboardData });
  expect(props.onChange).toHaveBeenLastCalledWith("model:codex/one");
  view.rerender(<MistyComposer {...props} referenceScope="different" />);
  fireEvent.paste(area, { clipboardData });
  expect(props.onChange).toHaveBeenCalledTimes(2);
  expect(props.onError).toHaveBeenCalledOnce();
  expect(props.onSubmit).not.toHaveBeenCalled();
});
