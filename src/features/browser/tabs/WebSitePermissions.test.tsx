import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";

const invoke = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/api/core", () => ({ invoke }));

import { WebPermissionAsk, WebSiteInfo } from "./WebSitePermissions";
import { addPermissionAsk, useWebPermissionAsks } from "./web_permissions";

beforeEach(() => {
  Element.prototype.scrollIntoView ??= () => undefined;
  invoke
    .mockReset()
    .mockImplementation(async (command: string) =>
      command === "browser_site_permissions" ? {} : undefined,
    );
  useWebPermissionAsks.setState({ asks: [] });
});

afterEach(cleanup);

const ask = (id: string) => ({
  id,
  page: "page-1",
  origin: "https://www.meet.example",
  kinds: ["camera" as const, "microphone" as const],
});

it("asks once for the page shown and remembers the answer", () => {
  render(<WebPermissionAsk viewId="page-1" />);
  expect(screen.queryByText(/wants to/)).toBeNull();
  act(() => addPermissionAsk(ask("a")));
  expect(screen.getByText("meet.example wants to use your camera and microphone")).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Allow" }));
  expect(invoke).toHaveBeenCalledWith("browser_site_permission_answer", {
    request: { id: "a", allow: true, remember: true },
  });
  expect(screen.queryByText(/wants to/)).toBeNull();
});

it("refuses for good or only this time", () => {
  render(<WebPermissionAsk viewId="page-1" />);
  act(() => addPermissionAsk(ask("a")));
  fireEvent.click(screen.getByRole("button", { name: "Don't allow" }));
  expect(invoke).toHaveBeenLastCalledWith("browser_site_permission_answer", {
    request: { id: "a", allow: false, remember: true },
  });
  act(() => addPermissionAsk(ask("b")));
  fireEvent.click(screen.getByRole("button", { name: "Dismiss" }));
  expect(invoke).toHaveBeenLastCalledWith("browser_site_permission_answer", {
    request: { id: "b", allow: false, remember: false },
  });
});

it("shows nothing about a page off the web", () => {
  const { container } = render(<WebSiteInfo url="about:blank" />);
  expect(container.textContent).toBe("");
  render(<WebSiteInfo url="not a url" />);
  expect(screen.queryByRole("button", { name: "Site information" })).toBeNull();
});

it("shows what a site may use and changes it", async () => {
  invoke.mockImplementation(async (command: string) =>
    command === "browser_site_permissions" ? { camera: true, location: false } : undefined,
  );
  render(<WebSiteInfo url="https://www.meet.example/room" />);
  fireEvent.click(screen.getByRole("button", { name: "Site information" }));
  expect(await screen.findByText("Connection is secure.")).toBeTruthy();
  expect(invoke).toHaveBeenCalledWith("browser_site_permissions", {
    request: { origin: "https://www.meet.example" },
  });
  await waitFor(() =>
    expect(screen.getByRole("combobox", { name: "Camera" }).textContent).toContain("Allow"),
  );
  expect(screen.getByRole("combobox", { name: "Location" }).textContent).toContain("Block");
  expect(screen.getByRole("combobox", { name: "Microphone" }).textContent).toContain("Ask");
  fireEvent.click(screen.getByRole("combobox", { name: "Microphone" }));
  fireEvent.click(await screen.findByRole("option", { name: "Block" }));
  expect(invoke).toHaveBeenCalledWith("browser_site_permission_set", {
    request: { origin: "https://www.meet.example", kind: "microphone", allow: false },
  });
});

it("says a plain http site isn't secure", async () => {
  render(<WebSiteInfo url="http://plain.example/" />);
  fireEvent.click(screen.getByRole("button", { name: "Site information" }));
  expect(await screen.findByText("Connection isn't secure.")).toBeTruthy();
});
