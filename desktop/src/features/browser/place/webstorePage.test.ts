import { expect, it, vi } from "vitest";
import source from "../../../../src-tauri/src/browser/webstore_page.js?raw";

it("stops scheduling frames once the store button matches its state", async () => {
  const doc = document.implementation.createHTMLDocument();
  const button = doc.createElement("button");
  button.textContent = "Add to Chrome";
  doc.body.appendChild(button);
  const frames: (() => void)[] = [];
  const binding = vi.fn();
  const page = { __mistyWebStoreAction: binding, __mistySyncWebStore: (_state: object) => {} };
  const id = "a".repeat(32);
  const location = new URL(`https://chromewebstore.google.com/detail/test/${id}`);
  new Function("document", "location", "globalThis", "requestAnimationFrame", source)(
    doc,
    location,
    page,
    (run: () => void) => frames.push(run),
  );
  doc.dispatchEvent(new Event("DOMContentLoaded"));
  const settle = async () => {
    for (let i = 0; i < 4; i++) {
      await Promise.resolve();
      frames.splice(0).forEach((run) => run());
    }
    await Promise.resolve();
    expect(frames).toHaveLength(0);
  };
  await settle();
  button.click();
  await settle();
  expect(binding).toHaveBeenCalledTimes(1);
  expect(button.disabled).toBe(true);
  page.__mistySyncWebStore({ installed: [id] });
  await settle();
  expect(button.textContent).toBe("Remove from Misty");
  expect(button.disabled).toBe(false);
});
