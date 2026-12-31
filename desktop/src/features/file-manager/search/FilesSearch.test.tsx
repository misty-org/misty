import { useRef, useState } from "react";
import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { Folder } from "lucide-react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty-ui/desktop";
import { answer, resetNative } from "@/features/file-manager/tests/native";

vi.mock("@/shared/platform/nativeInvoke", async () => ({
  invoke: (await import("@/features/file-manager/tests/native")).invoke,
}));
vi.mock(
  "@tauri-apps/api/webview",
  async () => (await import("@/features/file-manager/tests/native")).webview,
);
import { FilesSearch } from "./FilesSearch";
import type { FilesPlace } from "@/features/file-manager/model";

const place = {} as FilesPlace;
const onPlace = vi.fn();

function Search() {
  const [query, setQuery] = useState("");
  const field = useRef<HTMLInputElement>(null);
  return (
    <TooltipProvider>
      <FilesSearch
        query={query}
        onQuery={setQuery}
        searchRef={field}
        label="Search Home"
        suggest={{
          locations: [{ id: "d", label: "Downloads", detail: "Folder", icon: Folder, place }],
          onPlace,
          onEntry: vi.fn(),
        }}
      />
    </TooltipProvider>
  );
}
const field = () => screen.getByRole("combobox") as HTMLInputElement;

beforeEach(() => {
  resetNative();
  answer("files_search", []);
  onPlace.mockReset();
});
afterEach(cleanup);

it("keeps the keyboard in the field while it lists what it found", () => {
  render(<Search />);
  field().focus();
  fireEvent.change(field(), { target: { value: "down" } });
  const found = screen.getByRole("option", { name: /Downloads/ });
  expect(document.activeElement).toBe(field());
  fireEvent.click(found);
  expect(onPlace).toHaveBeenCalledWith(place);
  expect(screen.queryByRole("listbox")).toBeNull();
});

it("clears the search with Escape", () => {
  render(<Search />);
  field().focus();
  fireEvent.change(field(), { target: { value: "down" } });
  fireEvent.keyDown(field(), { key: "Escape" });
  expect(field().value).toBe("");
  expect(screen.queryByRole("listbox")).toBeNull();
});
