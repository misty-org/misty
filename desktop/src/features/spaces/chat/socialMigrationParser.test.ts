import JSZip from "jszip";
import { describe, expect, it } from "vitest";
import { parseDiscordExport, parseSlackZipExport } from "./socialMigrationParser";

describe("social_migration_parser", () => {
  it("parses Slack workspace zip, resolves mentions & threads, and skips DMs", async () => {
    const zip = new JSZip();
    zip.file("users.json", JSON.stringify([{ id: "U1", profile: { display_name: "Alice" } }]));
    zip.file(
      "channels.json",
      JSON.stringify([{ id: "C1", name: "engineering", is_archived: false }]),
    );
    zip.file("dms.json", JSON.stringify([{ id: "D1" }, { id: "D2" }]));
    zip.file(
      "engineering/2026-01-01.json",
      JSON.stringify([
        {
          type: "message",
          user: "U1",
          ts: "1735689600.000100",
          text: "Hello <@U1>!",
          files: [{ name: "spec.pdf" }],
        },
        {
          type: "message",
          user: "U1",
          ts: "1735689660.000200",
          thread_ts: "1735689600.000100",
          text: "Thread reply",
        },
      ]),
    );

    const bytes = await zip.generateAsync({ type: "uint8array" });
    const parsed = await parseSlackZipExport(bytes);
    expect(parsed.source).toBe("slack");
    expect(parsed.skippedDms).toBe(2);
    expect(parsed.channels).toHaveLength(1);
    expect(parsed.channels[0]?.name).toBe("engineering");
    expect(parsed.channels[0]?.messages).toHaveLength(2);
    expect(parsed.channels[0]?.messages[0]?.authorName).toBe("Alice");
    expect(parsed.channels[0]?.messages[0]?.text).toBe("Hello @Alice!");
    expect(parsed.channels[0]?.messages[0]?.attachments).toEqual(["spec.pdf"]);
    expect(parsed.channels[0]?.messages[1]?.threadParentId).toBe("1735689600.000100");
  });

  it("parses Discord JSON export and skips direct messages", async () => {
    const channelJson = JSON.stringify({
      channel: { id: "100", type: "GuildTextChat", name: "general" },
      messages: [
        {
          id: "m1",
          timestamp: "2026-05-01T12:00:00Z",
          content: "Welcome team",
          author: { name: "bob", nickname: "Bob" },
          attachments: [{ fileName: "banner.png" }],
        },
        {
          id: "m2",
          timestamp: "2026-05-01T12:05:00Z",
          content: "Glad to be here",
          author: { name: "carol" },
          reference: { messageId: "m1" },
        },
      ],
    });
    const parsed = await parseDiscordExport("general.json", channelJson);
    expect(parsed.channels).toHaveLength(1);
    expect(parsed.channels[0]?.messages[0]?.authorName).toBe("Bob");
    expect(parsed.channels[0]?.messages[1]?.threadParentId).toBe("m1");

    const dmJson = JSON.stringify({
      channel: { id: "200", type: "DirectTextChat", name: "DM" },
      messages: [{ id: "d1", content: "Private", author: { name: "bob" } }],
    });
    const dmParsed = await parseDiscordExport("dm.json", dmJson);
    expect(dmParsed.channels).toHaveLength(0);
    expect(dmParsed.skippedDms).toBe(1);
  });
});
