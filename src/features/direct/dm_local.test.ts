import { afterEach, describe, expect, it, vi } from "vitest";
import type { DirectConversation } from "./api";
import {
  agentDmClosed,
  closeAgentDm,
  closeDm,
  dmClosed,
  dmOwnName,
  renameDm,
  reopenAgentDm,
  reopenDm,
  useDmLocal,
} from "./dm_local";

const dm = (id: string, last?: string) =>
  ({ id, last_message_at: last }) as unknown as DirectConversation;

afterEach(() => {
  vi.useRealTimers();
  useDmLocal.getState().set({ names: {}, closed: {}, closedAgents: {} });
});

describe("a direct message's own name", () => {
  it("keeps a trimmed name and forgets it when cleared", () => {
    renameDm("dm_1", "  Book club  ");
    expect(dmOwnName("dm_1")).toBe("Book club");
    renameDm("dm_1", "   ");
    expect(dmOwnName("dm_1")).toBeUndefined();
  });
});

describe("closing a direct message", () => {
  it("stays closed until a newer message arrives", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-11-30T12:00:00Z"));
    closeDm("dm_1");
    const local = useDmLocal.getState().value;
    expect(dmClosed(dm("dm_1", "2026-11-30T11:00:00Z"), local)).toBe(true);
    expect(dmClosed(dm("dm_1"), local)).toBe(true);
    expect(dmClosed(dm("dm_1", "2026-11-30T13:00:00Z"), local)).toBe(false);
    expect(dmClosed(dm("dm_2"), local)).toBe(false);
  });

  it("opens again when reopened, and reopening an open one changes nothing", () => {
    closeDm("dm_1");
    reopenDm("dm_1");
    expect(dmClosed(dm("dm_1"), useDmLocal.getState().value)).toBe(false);
    const before = useDmLocal.getState().value;
    reopenDm("dm_1");
    expect(useDmLocal.getState().value).toBe(before);
  });

  it("closes an agent's chat the same way", () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date("2026-11-30T12:00:00Z"));
    closeAgentDm("ag_1");
    const local = useDmLocal.getState().value;
    expect(agentDmClosed("ag_1", "2026-11-30T11:00:00Z", local)).toBe(true);
    expect(agentDmClosed("ag_1", "2026-11-30T12:30:00Z", local)).toBe(false);
    reopenAgentDm("ag_1");
    expect(agentDmClosed("ag_1", "2026-11-30T11:00:00Z", useDmLocal.getState().value)).toBe(false);
    const before = useDmLocal.getState().value;
    reopenAgentDm("ag_1");
    expect(useDmLocal.getState().value).toBe(before);
  });
});
