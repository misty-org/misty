import { expect, it } from "vitest";
import { retyped, sendWhileComposing } from "./composing";

it("types only what changed", () => {
  expect(retyped("", "l")).toBe("l");
  expect(retyped("pw", "pwd")).toBe("d");
  expect(retyped("gti", "git ")).toBe("\x7f\x7fit ");
  expect(retyped("ls", "l")).toBe("\x7f");
  expect(retyped("ls", "ls\n")).toBe("\r");
  expect(retyped("a👍", "a")).toBe("\x7f");
});

it("sends each letter while a word is still being composed", () => {
  const host = document.createElement("div");
  const field = host.appendChild(document.createElement("textarea"));
  const sent: string[] = [];
  let leaked = 0;
  for (const name of ["compositionstart", "input"]) field.addEventListener(name, () => leaked++);
  sendWhileComposing(host, (data) => {
    sent.push(data);
    return data === "c";
  });
  const change = (value: string, isComposing: boolean) => {
    field.dispatchEvent(new InputEvent("beforeinput", { bubbles: true, isComposing }));
    field.value = value;
    field.dispatchEvent(new InputEvent("input", { bubbles: true, isComposing }));
  };
  field.dispatchEvent(new CompositionEvent("compositionstart", { bubbles: true }));
  change("l", true);
  change("ls", true);
  change("ls ", false);
  expect(field.value).toBe("");
  change("c", true);
  expect(field.value).toBe("");
  expect(sent).toEqual(["l", "s", " ", "c"]);
  expect(leaked).toBe(0);
});
