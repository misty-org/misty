import { cleanup, fireEvent, render, screen } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const m = vi.hoisted(() => ({
  resource: { data: undefined as unknown, loading: false, error: undefined as unknown },
  sendHandoff: vi.fn(),
  otherMembers: vi.fn(),
}));

vi.mock("@/api/cache/cached_resource", () => ({
  useCachedResource: (_key: string, loader: () => unknown) => {
    loader();
    return m.resource;
  },
}));
vi.mock("@/api/client/session", () => ({ readAPIAccountId: () => "acct" }));
vi.mock("@/features/agents/spaces-gateway/spaces_gateway", () => ({
  spacesGateway: { get: () => ({ sendHandoff: m.sendHandoff, otherMembers: m.otherMembers }) },
}));

import { HandOffDialog } from "./HandOffDialog";

const space = { id: "sp", name: "Team" };

beforeEach(() => {
  m.resource = { data: [{ userId: "u1", name: "Ana" }], loading: false, error: undefined };
  m.sendHandoff.mockReset().mockResolvedValue(undefined);
  m.otherMembers.mockReset();
});
afterEach(cleanup);

describe("HandOffDialog", () => {
  it("hands the draft to the only other member", async () => {
    const onClose = vi.fn();
    render(
      <HandOffDialog space={space} draft="  Please review the pricing page  " onClose={onClose} />,
    );
    expect(screen.getByText("Hand off in Team")).toBeTruthy();
    expect((screen.getByRole("textbox") as HTMLTextAreaElement).value).toBe(
      "Please review the pricing page",
    );
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(m.sendHandoff).toHaveBeenCalledWith("sp", "u1", "Please review the pricing page");
    expect(m.otherMembers).toHaveBeenCalledWith("sp");
  });

  it("asks who to hand off to when there are several people, and for words", async () => {
    m.resource = {
      data: [
        { userId: "u1", name: "Ana" },
        { userId: "u2", name: "Ben" },
      ],
      loading: false,
      error: undefined,
    };
    render(<HandOffDialog space={{ id: "sp", name: "" }} draft="" onClose={vi.fn()} />);
    expect(screen.getByText("Hand off in this Space")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(await screen.findByText("Choose who to hand this to.")).toBeTruthy();
  });

  it("asks for a message before sending", async () => {
    render(<HandOffDialog space={space} draft="   " onClose={vi.fn()} />);
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(await screen.findByText("Write what you're handing off first.")).toBeTruthy();
    expect(m.sendHandoff).not.toHaveBeenCalled();
  });

  it("says a long draft was shortened to fit", () => {
    render(<HandOffDialog space={space} draft={"x".repeat(3100)} onClose={vi.fn()} />);
    expect(screen.getByText("Your message, shortened to fit")).toBeTruthy();
    expect((screen.getByRole("textbox") as HTMLTextAreaElement).value).toHaveLength(2980);
  });

  it("says when the handoff couldn't be sent and lets it be tried again", async () => {
    m.sendHandoff.mockRejectedValueOnce(new Error("no"));
    const onClose = vi.fn();
    render(<HandOffDialog space={space} draft="hi" onClose={onClose} />);
    fireEvent.change(screen.getByRole("textbox"), { target: { value: "hello there" } });
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    expect(await screen.findByText("The handoff couldn't be sent. Try again.")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Send" }));
    await vi.waitFor(() => expect(onClose).toHaveBeenCalled());
    expect(m.sendHandoff).toHaveBeenLastCalledWith("sp", "u1", "hello there");
  });

  it("waits for the members, and says when they couldn't be loaded", () => {
    m.resource = { data: undefined, loading: true, error: undefined };
    const view = render(<HandOffDialog space={space} draft="x" onClose={vi.fn()} />);
    expect((screen.getByRole("button", { name: "Send" }) as HTMLButtonElement).disabled).toBe(true);
    view.unmount();
    m.resource = { data: undefined, loading: false, error: new Error("x") };
    render(<HandOffDialog space={space} draft="x" onClose={vi.fn()} />);
    expect(screen.getByText(/Couldn't load the people in this Space/)).toBeTruthy();
  });

  it("closes on Cancel", () => {
    const onClose = vi.fn();
    render(<HandOffDialog space={space} draft="x" onClose={onClose} />);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onClose).toHaveBeenCalled();
  });
});
