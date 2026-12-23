import { beforeEach, expect, it } from "vitest";
import { activeLayoutView } from "./layout_tabs";
import { workspaceSurfaceFromRoute } from "@/features/app-windows/tabs/route_surface";
import { useWorkspaceStore } from "@/features/app-windows/tabs/use_workspace_store";

const store = () => useWorkspaceStore.getState();
const open = (route: string) => store().openDestination(workspaceSurfaceFromRoute(route)!);

beforeEach(() => {
  store().reset();
});

it("keeps each page's history to itself, so back in one page never lands in another", () => {
  const home = open("/spaces/one/home");
  store().updateViewRoute(home.id, "/spaces/one/home?filter=notes");
  store().updateViewRoute(home.id, "/spaces/one/home?filter=drawings");

  const chat = open("/spaces/one/chat");
  store().updateViewRoute(chat.id, "/spaces/one/chat?conversation=c1");
  expect(chat.id).not.toBe(home.id);

  expect(store().navigatePane(-1)).toMatchObject({ id: chat.id, route: "/spaces/one/chat" });
  expect(store().navigatePane(-1)).toBeNull();

  store().focusView(home.id);
  expect(store().navigatePane(-1)).toMatchObject({
    id: home.id,
    route: "/spaces/one/home?filter=notes",
  });
  expect(store().navigatePane(-1)).toMatchObject({ id: home.id, route: "/spaces/one/home" });
  expect(store().navigatePane(-1)).toBeNull();
  expect(store().navigatePane(1)).toMatchObject({ route: "/spaces/one/home?filter=notes" });
});

it("gives each split pane its own history too", () => {
  const first = open("/spaces/one/home");
  const paneId = store().splitPane(store().layout.focusedPaneId, "right")!;
  const second = open("/spaces/two/home");
  store().updateViewRoute(first.id, "/spaces/one/home?filter=notes");
  store().updateViewRoute(second.id, "/spaces/two/home?filter=code");

  store().focusPane(paneId);
  expect(store().navigatePane(-1, paneId)).toMatchObject({
    id: second.id,
    route: "/spaces/two/home",
  });
  store().focusView(first.id);
  expect(activeLayoutView(store().layout)?.route).toBe("/spaces/one/home?filter=notes");
  expect(store().navigatePane(-1)).toMatchObject({ id: first.id, route: "/spaces/one/home" });
});
