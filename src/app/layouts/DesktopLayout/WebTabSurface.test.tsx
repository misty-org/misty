import { act, cleanup, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

type PageProps = {
  tabId: string;
  spaceId: string;
  spaceName(id: string): string;
  onShowFiles(spaceId: string): void;
  onSwitchTab(id: string): void;
  onOpenBeside(url: string): void;
  onAddToChat(file: File): Promise<void>;
};

const host = vi.hoisted(() => ({
  page: undefined as PageProps | undefined,
  opened: [] as string[],
  beside: [] as [string, string][],
  attach: vi.fn(async (_file: File) => ({ agentId: "scout", conversationId: "c1" })),
}));

vi.mock("@/features/agents", () => ({ attachFileToChat: host.attach }));
vi.mock("@/features/browser", () => ({
  webTabIdOfRoute: (route: string) => /^\/browser\/(web-\w+)$/.exec(route)?.[1] ?? "",
  webTabRoutePrefix: "/browser/",
  webTabRouteFor: (url: string) => `/browser/for?${url}`,
  WebTabPage: (props: PageProps) => {
    host.page = props;
    return <p>{`Page ${props.tabId} in ${props.spaceId}`}</p>;
  },
}));
vi.mock("@/features/spaces", () => ({
  useSpacesStore: (select: (state: { spaces: { id: string; name: string }[] }) => unknown) =>
    select({ spaces: [{ id: "team", name: "Team" }] }),
  useWindowSpace: () => ({ id: "team" }),
}));
vi.mock("@/shared/lib/open_route", () => ({
  requestOpenRoute: (route: string) => host.opened.push(route),
}));
vi.mock("./space_navigation", () => ({
  agentChatRoute: (agent: string, conversation: string) =>
    `/agents?agent=${agent}&conversation=${conversation}`,
  openWorkspaceRouteIn: (route: string, place: string) => host.beside.push([route, place]),
}));
vi.mock("./WebTabTranslator", () => ({ webTabTranslator: {} }));

const { WebTabSurface } = await import("./WebTabSurface");

const tab = (route: string) => ({ id: "view-1", route }) as never;

beforeEach(() => {
  host.page = undefined;
  host.opened.length = 0;
  host.beside.length = 0;
  host.attach.mockClear();
});
afterEach(cleanup);

describe("a web tab's page", () => {
  it("shows the tab's page in the window's Space", () => {
    render(<WebTabSurface tab={tab("/browser/web-abcdefgh")} />);
    expect(screen.getByText("Page web-abcdefgh in team")).toBeTruthy();
    expect(host.page!.spaceName("team")).toBe("Team");
    expect(host.page!.spaceName("gone")).toBe("Space");
  });

  it("shows a quiet pane for a route that names no tab", () => {
    render(<WebTabSurface tab={tab("/browser/nope")} />);
    expect(host.page).toBeUndefined();
  });

  it("opens Files, another tab, a page beside it, and the chat a file was added to", async () => {
    render(<WebTabSurface tab={tab("/browser/web-abcdefgh")} />);
    host.page!.onShowFiles("my team");
    host.page!.onSwitchTab("web-zzzzzzzz");
    host.page!.onOpenBeside("https://example.org");
    await act(async () => host.page!.onAddToChat(new File(["x"], "shot.png")));
    expect(host.opened).toEqual([
      "/spaces/my%20team/files",
      "/browser/web-zzzzzzzz",
      "/agents?agent=scout&conversation=c1",
    ]);
    expect(host.beside).toEqual([["/browser/for?https://example.org", "right"]]);
  });

  it("opens no chat when the file went nowhere", async () => {
    host.attach.mockResolvedValueOnce({ agentId: "", conversationId: "" });
    render(<WebTabSurface tab={tab("/browser/web-abcdefgh")} />);
    await act(async () => host.page!.onAddToChat(new File(["x"], "shot.png")));
    expect(host.opened).toEqual([]);
  });
});
