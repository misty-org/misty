import { beforeEach, describe, expect, it, vi } from "vitest";
import type { LocalToolRejected } from "@/features/agents/tools/host";
import { spaceTools } from "@/features/agents/tools/space_tools";
import { SPACES, call, refusedWith, serve } from "./test_routes";

vi.mock("@/api/client", async (original) => ({
  ...(await original<object>()),
  apiRequest: vi.fn(),
}));
vi.mock("@/features/agents/tools/run_contexts", async (original) => ({
  ...(await original<object>()),
  runSpaceId: vi.fn(async () => "s1"),
}));

const tool = (name: string) => spaceTools[name];
const refusal = (error: unknown) => (error as LocalToolRejected).message;

beforeEach(() => vi.clearAllMocks());

describe("forbidden destructive space tools", () => {
  it("does not expose item.delete or spaces.delete", () => {
    expect(spaceTools["item.delete"]).toBeUndefined();
    expect(spaceTools["spaces.delete"]).toBeUndefined();
  });
});

describe("item.rename", () => {
  it("renames a thread in its Space", async () => {
    const calls = serve({
      ...SPACES,
      "GET /spaces/s1/conversations": { conversations: [{ id: "t", title: "Old" }] },
      "PATCH /spaces/s1/conversations/t": { id: "t", title: "New" },
    });
    await expect(
      call(tool("item.rename"), { kind: "thread", id: "t", name: " New ", space: "Work" }),
    ).resolves.toEqual({ renamed: "thread", id: "t", name: "New" });
    expect(calls.find((request) => request.method === "PATCH")?.body).toEqual({ title: "New" });
  });

  it("says what it can't rename", async () => {
    serve({ ...SPACES, "GET /spaces/s1/conversations": { conversations: [] } });
    await expect(
      call(tool("item.rename"), { kind: "thread", id: "t", name: "x", space: "s1" }).catch(refusal),
    ).resolves.toBe("no thread t that you can rename");
    serve({
      ...SPACES,
      "GET /spaces/s1/conversations": { conversations: [{ id: "t", title: "T" }] },
      "PATCH /spaces/s1/conversations/t": refusedWith(403, "forbidden"),
    });
    await expect(
      call(tool("item.rename"), { kind: "thread", id: "t", name: "x", space: "s1" }).catch(refusal),
    ).resolves.toBe("no thread t that you can rename");
    await expect(
      call(tool("item.rename"), { kind: "drawing", id: "d", name: "x", space: "s1" }).catch(
        refusal,
      ),
    ).resolves.toBe("The arguments do not match this tool's input schema.");
  });
});

describe("space.list", () => {
  it("shows only the run's home Space", async () => {
    serve(SPACES);
    await expect(call(tool("space.list"), {})).resolves.toEqual({
      spaces: [{ id: "s1", name: "Work", shared: true, home: true }],
    });
  });
});

describe("space.manage", () => {
  const manage = (input: Record<string, unknown>) => call(tool("space.manage"), input);

  it("creates once for a retried call", async () => {
    const calls = serve({ "POST /spaces": { space: { id: "s9", name: "New", role: "owner" } } });
    await expect(manage({ action: "create", name: "New" })).resolves.toEqual({
      space: { id: "s9", name: "New" },
    });
    expect(calls[0].headers).toEqual({ "Idempotency-Key": "agent:run-1:call-1" });
    await expect(manage({ action: "create" }).catch(refusal)).resolves.toBe("create needs a name");
  });

  it("renames, invites and resends", async () => {
    const calls = serve({
      ...SPACES,
      "PATCH /spaces/s1": { name: "Renamed" },
      "POST /spaces/s1/invitations": { id: "i", link: "misty://x", emailed: true },
      "POST /spaces/s1/invitations/i/resend": { id: "i", link: "misty://y" },
      "GET /spaces/s1/invitations": { invitations: [{ id: "i" }] },
    });
    await expect(manage({ action: "rename", space: "s1", name: "Renamed" })).resolves.toEqual({
      space: { id: "s1", name: "Renamed" },
    });
    await expect(manage({ action: "invite", space: "s1", email: "a@b.test" })).resolves.toEqual({
      invited: "a@b.test",
      invitation_id: "i",
      link: "misty://x",
      emailed: true,
    });
    expect(calls[calls.length - 1].body).toEqual({ email: "a@b.test" });
    await expect(
      manage({ action: "resend_invitation", space: "s1", invitation_id: "i" }),
    ).resolves.toEqual({ resent: "i", link: "misty://y", emailed: false });
    await expect(manage({ action: "list_invitations", space: "s1" })).resolves.toEqual({
      invitations: [{ id: "i" }],
    });
  });

  it("rejects destructive actions and refuses invalid inputs in words the model can act on", async () => {
    serve(SPACES);
    await expect(
      manage({ action: "invite", space: "s1", email: "nope" }).catch(refusal),
    ).resolves.toBe("invite needs the person's email address");
    await expect(manage({ action: "rename", name: "x" }).catch(refusal)).resolves.toBe(
      "pass space; call space_list for names and ids",
    );
    for (const forbidden of ["delete", "remove_member", "cancel_invitation", "leave", "explode"]) {
      await expect(manage({ action: forbidden, space: "s1" }).catch(refusal)).resolves.toBe(
        "The arguments do not match this tool's input schema.",
      );
    }
    for (const [status, code, message] of [
      [403, "forbidden", "only the Space owner can do that"],
      [404, "not_found", "that Space, member or invitation was not found"],
      [400, "invalid_request", "those values are not valid for this action"],
      [409, "space_people_limit_reached", "this account has reached its plan limit for that"],
    ] as const) {
      serve({ ...SPACES, "PATCH /spaces/s1": refusedWith(status, code) });
      await expect(
        manage({ action: "rename", space: "s1", name: "New" }).catch(refusal),
      ).resolves.toBe(message);
    }
  });
});
