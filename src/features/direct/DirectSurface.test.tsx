import { cleanup, render, screen } from "@testing-library/react";
import { MemoryRouter } from "react-router-dom";
import { afterEach, expect, it, vi } from "vitest";

const titles = vi.hoisted(() => vi.fn());
vi.mock("@/features/app-windows", () => ({ useWorkspaceViewTitle: titles }));
vi.mock("./DmView", () => ({ DmView: ({ dmId }: { dmId: string }) => <p>{`Chat ${dmId}`}</p> }));
vi.mock("./FriendsPage", () => ({ FriendsPage: () => <p>Friends list</p> }));

import { DirectSurface } from "./DirectSurface";

const at = (path: string) =>
  render(
    <MemoryRouter initialEntries={[path]}>
      <DirectSurface tab={{ id: "tab_1" } as never} />
    </MemoryRouter>,
  );

afterEach(cleanup);

it("opens a conversation from its address, decoding its id", () => {
  at("/dms/dm%201/extra");
  expect(screen.getByText("Chat dm 1")).toBeTruthy();
});

it("keeps a malformed id as it is", () => {
  at("/dms/%E0%A4%A");
  expect(screen.getByText("Chat %E0%A4%A")).toBeTruthy();
});

it("shows Friends anywhere else and names the tab", () => {
  at("/friends");
  expect(screen.getByText("Friends list")).toBeTruthy();
  expect(titles).toHaveBeenCalledWith("tab_1", "Friends");
});
