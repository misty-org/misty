import { expect, it } from "vitest";
import { microphoneFailure } from "./call_words";

it("explains why the microphone failed", () => {
  const said = (error: unknown) => microphoneFailure(error, "fallback", "Allow it.");
  const named = (name: string) => Object.assign(new Error("x"), { name });
  expect(said(named("NotAllowedError"))).toBe(
    "Misty isn’t allowed to use the microphone. Allow it.",
  );
  expect(said(named("NotFoundError"))).toBe("No microphone was found.");
  expect(said(named("OverconstrainedError"))).toBe("No microphone was found.");
  expect(said(named("NotReadableError"))).toMatch(/Another app/);
  expect(said("odd")).toBe("fallback");
});
