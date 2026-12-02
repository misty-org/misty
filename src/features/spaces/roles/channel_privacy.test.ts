import { describe, expect, it } from "vitest";
import type { ChannelOverwrite, SpaceConversation } from "@/features/spaces/api/dto/entities";
import { allowedRoleIds, withPrivacy } from "./channel_privacy";

describe("a channel's privacy", () => {
  it("names the roles allowed to read a private channel", () => {
    const conversation = {
      overwrites: [
        { role_id: "everyone", allow: [], deny: ["messages.read"] },
        { role_id: "mods", allow: ["messages.read"], deny: [] },
        { role_id: "crew", allow: ["messages.write"], deny: [] },
      ],
    } as unknown as SpaceConversation;
    expect(allowedRoleIds(conversation)).toEqual(["mods"]);
    expect(allowedRoleIds(null)).toEqual([]);
  });

  it("makes a channel private to the chosen roles, keeping their other overwrites", () => {
    const current: ChannelOverwrite[] = [{ role_id: "crew", allow: ["messages.write"], deny: [] }];
    expect(withPrivacy(current, "everyone", true, ["mods", "everyone"])).toEqual([
      { role_id: "crew", allow: ["messages.write"], deny: [] },
      { role_id: "everyone", allow: [], deny: ["messages.read"] },
      { role_id: "mods", allow: ["messages.read"], deny: [] },
    ]);
  });

  it("opens a channel back up, dropping overwrites left empty", () => {
    const current: ChannelOverwrite[] = [
      { role_id: "everyone", allow: [], deny: ["messages.read"] },
      { role_id: "mods", allow: ["messages.read", "messages.manage"], deny: [] },
    ];
    expect(withPrivacy(current, "everyone", false, ["mods"])).toEqual([
      { role_id: "mods", allow: ["messages.manage"], deny: [] },
    ]);
  });
});
