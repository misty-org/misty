import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { TooltipProvider } from "@misty/ui";
import { ChatsViewToggle, ModeSidebarHeader } from "./ModeSidebar";

vi.mock("@/features/spaces", () => ({
  useSpacesStore: (select: (store: unknown) => unknown) =>
    select({ spaces: [{ id: "s1", name: "Design" }] }),
  useWindowSpace: () => ({ id: "s1", name: "Design" }),
}));

afterEach(cleanup);

describe("ChatsViewToggle and ModeSidebarHeader", () => {
  it("renders Channels and Direct Messages inside one ChoiceGroup well container", () => {
    const onChange = vi.fn();
    render(
      <TooltipProvider>
        <ChatsViewToggle value="channels" onChange={onChange} />
      </TooltipProvider>,
    );
    const group = screen.getByRole("radiogroup", { name: "Chats view" });
    expect(group.dataset.slot).toBe("choice-group");
    const channels = screen.getByRole("radio", { name: "Channels" });
    const dms = screen.getByRole("radio", { name: "Direct Messages" });
    expect(channels.getAttribute("aria-checked")).toBe("true");
    expect(dms.getAttribute("aria-checked")).toBe("false");
    fireEvent.click(dms);
    expect(onChange).toHaveBeenCalledWith("dms");
  });

  it("omits the separate three-dots Space menu button from ModeSidebarHeader", () => {
    render(
      <TooltipProvider>
        <ModeSidebarHeader
          spaceId="s1"
          spaceSwitcher={<button type="button">Switch Space, Design</button>}
          trailing={<ChatsViewToggle value="channels" onChange={vi.fn()} />}
        />
      </TooltipProvider>,
    );
    expect(screen.queryByRole("button", { name: /Manage Design/ })).toBeNull();
    expect(screen.getByRole("radiogroup", { name: "Chats view" })).toBeTruthy();
  });
});
