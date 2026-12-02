import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { SpaceConversation, SpaceMember } from "@/features/spaces/api/dto/entities";
import type { MentionableAgent } from "@/features/spaces/chat/use_space_message_spans_store";

const api = vi.hoisted(() => ({
  addConversationMembers: vi.fn(),
  addConversationAgent: vi.fn(),
  removeConversationAgent: vi.fn(),
}));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));

vi.mock("@/features/spaces/api/api", async (original) => ({
  ...(await original<object>()),
  spacesAPI: api,
}));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));

import { AddPeopleDialog, ConversationAgentsDialog } from "./GroupDirectDialogs";

const person = (user_id: string) => ({ kind: "person", user_id }) as never;
const member = (user_id: string, name: string) => ({ user_id, name }) as SpaceMember;
const group = (participants: unknown[]) =>
  ({ id: "dm", kind: "dm", participants }) as unknown as SpaceConversation;

const row = (name: string) => screen.getByText(name).closest("[data-slot='list-row']")!;
const open = (name: string) =>
  fireEvent.click(row(name).querySelector("[data-slot='list-row-open']")!);

beforeEach(() => {
  Object.values(api).forEach((mock) => mock.mockReset());
  ui.notify.mockReset();
});

afterEach(cleanup);

describe("adding people to a group direct message", () => {
  function show(conversation = group([person("me"), person("ana")])) {
    const onChanged = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <AddPeopleDialog
        spaceId="sp"
        conversation={conversation}
        members={[member("me", "Me"), member("ana", "Ana"), member("bo", "Bo"), member("cy", "Cy")]}
        open
        onOpenChange={onOpenChange}
        onChanged={onChanged}
      />,
    );
    return { onChanged, onOpenChange };
  }

  it("lists only who isn't in it yet and adds the people picked", async () => {
    const updated = group([person("me"), person("ana"), person("cy")]);
    api.addConversationMembers.mockResolvedValue(updated);
    const { onChanged, onOpenChange } = show();
    expect(screen.queryByText("Ana")).toBeNull();
    const add = screen.getByRole("button", { name: "Add" }) as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    open("Bo");
    open("Cy");
    open("Bo");
    expect(row("Cy").getAttribute("data-checked")).toBe("true");
    fireEvent.click(add);
    await waitFor(() => expect(onChanged).toHaveBeenCalledWith(updated));
    expect(api.addConversationMembers).toHaveBeenCalledWith("sp", "dm", ["cy"]);
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("stops picking once the group would pass ten people", () => {
    show(
      group(
        Array.from({ length: 9 }, (_, index) => person(`p${index}`)).concat(
          person("me"),
          person("ana"),
        ),
      ),
    );
    expect(row("Bo").getAttribute("data-disabled")).toBe("true");
  });

  it("lets nobody be picked once only one more fits, after the first", () => {
    show(
      group(
        Array.from({ length: 7 }, (_, index) => person(`p${index}`)).concat(
          person("me"),
          person("ana"),
        ),
      ),
    );
    open("Bo");
    expect(row("Cy").getAttribute("data-disabled")).toBe("true");
    expect(row("Bo").getAttribute("data-disabled")).toBeNull();
  });

  it("says when everyone is already in it", () => {
    render(
      <AddPeopleDialog
        spaceId="sp"
        conversation={group([person("me")])}
        members={[member("me", "Me")]}
        open
        onOpenChange={() => undefined}
        onChanged={() => undefined}
      />,
    );
    expect(screen.getByText("Everyone in this Space is already here.")).toBeTruthy();
  });

  it("says why they couldn't be added", async () => {
    api.addConversationMembers.mockRejectedValue(new Error("Too many"));
    const { onChanged } = show();
    open("Bo");
    fireEvent.click(screen.getByRole("button", { name: "Add" }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith(
        expect.objectContaining({ message: "Couldn't add. Too many" }),
      ),
    );
    expect(onChanged).not.toHaveBeenCalled();
  });

  it("forgets the picks when closed", () => {
    const { onOpenChange } = show();
    open("Bo");
    fireEvent.keyDown(document.activeElement ?? document.body, { key: "Escape" });
    expect(onOpenChange).toHaveBeenCalledWith(false);
    fireEvent.click(screen.getByRole("button", { name: "Cancel" }));
    expect(onOpenChange).toHaveBeenCalledTimes(2);
  });
});

describe("the agents in a group direct message", () => {
  const agents = [
    { agent_id: "scout", agent_name: "Scout" },
    { agent_id: "nova", agent_name: "Nova" },
  ] as MentionableAgent[];

  function show(list: readonly MentionableAgent[] = agents) {
    const onChanged = vi.fn();
    const onOpenChange = vi.fn();
    render(
      <ConversationAgentsDialog
        spaceId="sp"
        conversation={group([
          person("me"),
          { kind: "agent", agent_id: "scout", owner_user_id: "me" },
          { kind: "agent", agent_id: "nova", owner_user_id: "someone" },
        ])}
        currentUserId="me"
        agents={list}
        open
        onOpenChange={onOpenChange}
        onChanged={onChanged}
      />,
    );
    return { onChanged, onOpenChange };
  }

  it("takes out an agent of the person's that is in, and brings in one that isn't", async () => {
    api.removeConversationAgent.mockResolvedValue(undefined);
    api.addConversationAgent.mockResolvedValue(undefined);
    const { onChanged, onOpenChange } = show();
    expect(row("Scout").getAttribute("data-checked")).toBe("true");
    expect(row("Nova").getAttribute("data-checked")).toBeNull();
    open("Scout");
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(1));
    expect(api.removeConversationAgent).toHaveBeenCalledWith("sp", "dm", "scout");
    open("Nova");
    await waitFor(() => expect(onChanged).toHaveBeenCalledTimes(2));
    expect(api.addConversationAgent).toHaveBeenCalledWith("sp", "dm", "nova", "Nova");
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(onOpenChange).toHaveBeenCalledWith(false);
  });

  it("says why an agent couldn't be changed", async () => {
    api.addConversationAgent.mockRejectedValue(new Error("Offline"));
    const { onChanged } = show();
    open("Nova");
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith(
        expect.objectContaining({ message: "Couldn't change agents. Offline" }),
      ),
    );
    expect(onChanged).not.toHaveBeenCalled();
  });

  it("says when the person has no agents", () => {
    show([]);
    expect(screen.getByText("You have no agents to add.")).toBeTruthy();
  });
});
