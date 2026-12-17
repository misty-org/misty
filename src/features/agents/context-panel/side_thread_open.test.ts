import { beforeEach, expect, it, vi } from "vitest";
import { sidePanelWidened, useSidePanel } from "./side_panel_store";
const options = vi.hoisted(() => ({ sideThreadOpenTarget: "panel" }));
vi.mock("@/features/settings/chat_options", () => ({ chatOptions: () => options }));
vi.mock("@/shared/lib/device_setting", () => ({
  createDeviceSetting: () => ({
    subscribe: vi.fn(),
    getState: () => ({ value: {}, set: vi.fn() }),
  }),
}));
const state = useSidePanel.getState;
const wide = () => sidePanelWidened(state());
beforeEach(() => {
  options.sideThreadOpenTarget = "panel";
  useSidePanel.setState({
    active: null,
    panes: [],
    widened: false,
    threadWide: undefined,
    parked: false,
    panelOpen: false,
  });
});
it.each(["sideChat", "tasks"] as const)(
  "opens %s in the preferred view, with a one-time opposite action",
  (pane) => {
    state().open(pane, false);
    expect(wide()).toBe(false);
    state().open(pane, true);
    expect(wide()).toBe(true);
    state().toggleWidened();
    expect(wide()).toBe(false);
    options.sideThreadOpenTarget = "main";
    state().open(pane, false);
    expect(wide()).toBe(true);
    expect(state().widened).toBe(false);
    state().open(pane, true);
    expect(wide()).toBe(false);
    state().open("browser");
    expect(wide()).toBe(false);
    state().toggleWidened();
    state().open(pane, true);
    expect(wide()).toBe(false);
    state().select("browser");
    expect(wide()).toBe(true);
  },
);
it("keeps the chosen width after a side draft becomes a thread and normal tools retain their width", () => {
  state().open("sideChat", true);
  state().open("sideChat");
  expect(wide()).toBe(true);
  state().open("tasks");
  expect(wide()).toBe(false);
});
