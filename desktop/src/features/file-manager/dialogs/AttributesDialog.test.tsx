import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { answer, resetNative, sent } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
import { AttributesDialog } from "./AttributesDialog";

const open = (kind: "file" | "folder", permissions: string) => {
  const entry = {
    name: "build",
    path: "/a/build",
    kind,
    size: 1,
    modifiedMs: Date.UTC(2026, 0, 5, 10, 30),
    createdMs: 0,
    hidden: false,
  };
  answer("op:files.info", { entry, kindLabel: "", parent: "/a", permissions, ownedByYou: true });
  answer("op:files.set_attributes", entry);
  const onClose = vi.fn();
  render(
    <TooltipProvider>
      <AttributesDialog path="/a/build" onSaved={vi.fn()} onClose={onClose} />
    </TooltipProvider>,
  );
  return onClose;
};
const box = (name: string) => screen.findByRole("checkbox", { name });
const save = async (onClose: ReturnType<typeof vi.fn>) => {
  fireEvent.click(screen.getByRole("button", { name: "Save" }));
  await waitFor(() => expect(onClose).toHaveBeenCalled());
};

beforeEach(() => resetNative());
afterEach(cleanup);

it("changes who can run a file", async () => {
  const onClose = open("file", "rwxr--r--");
  expect((await box("Owner can run")).getAttribute("aria-checked")).toBe("true");
  fireEvent.click(await box("Owner can run"));
  fireEvent.click(await box("Everyone can run"));
  await save(onClose);
  expect(sent("op:files.set_attributes")[0]).toMatchObject({ mode: 0o645 });
});

it("calls it opening for a folder, and leaves permissions alone when none changed", async () => {
  const onClose = open("folder", "rwxr-xr-x");
  expect((await box("Group can open")).getAttribute("aria-checked")).toBe("true");
  await save(onClose);
  expect(sent("op:files.set_attributes")[0].mode).toBeUndefined();
});
