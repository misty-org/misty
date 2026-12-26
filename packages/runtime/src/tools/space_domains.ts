import { catalogAction, optNum, optStr, requireClients, str } from "./catalog_action.js";
import type { MistyToolContext } from "./domains.js";
import { jsonResult, textResult, type DomainSpec } from "./router.js";
import { createTeamDomain } from "./team_domain.js";

function decodeBase64Bytes(base64: string): Uint8Array {
  const binary = atob(base64);
  const bytes = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) bytes[i] = binary.charCodeAt(i);
  return bytes;
}

export function createSpaceDomains(): DomainSpec<MistyToolContext>[] {
  const spaces: DomainSpec<MistyToolContext> = {
    name: "spaces",
    description:
      "Space chat, channels (including 'general'), threads, members, roles, private reply drafts, and invitations.",
    actions: [
      catalogAction("spaces", "list", {}, async (_input, ctx) =>
        jsonResult(await requireClients(ctx).spaces.listSpaces()),
      ),
      catalogAction(
        "spaces",
        "info",
        { spaceId: { type: "string" } },
        async (input, ctx) => jsonResult(await requireClients(ctx, str(input, "spaceId")).spaces.info()),
        "(spaceId)",
      ),
      catalogAction(
        "spaces",
        "channels_list",
        { spaceId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx, str(input, "spaceId")).spaces.channels()),
        "(spaceId)",
      ),
      catalogAction(
        "spaces",
        "channel_create",
        {
          spaceId: { type: "string" },
          title: { type: "string" },
          kind: { type: "string" },
          categoryId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.createChannel({
              title: str(input, "title"),
              kind: optStr(input, "kind"),
              categoryId: optStr(input, "categoryId"),
            }),
          ),
        "(spaceId, title)",
      ),
      catalogAction(
        "spaces",
        "channel_update",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          title: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.updateChannel(
              str(input, "channelId"),
              { title: str(input, "title") },
            ),
          ),
        "(spaceId, channelId, title)",
      ),
      catalogAction(
        "spaces",
        "messages_read",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          before: { type: ["string", "number"] },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.readMessages(
              str(input, "channelId"),
              {
                before:
                  typeof input.before === "string" || typeof input.before === "number"
                    ? input.before
                    : undefined,
                limit: optNum(input, "limit"),
              },
            ),
          ),
        "(spaceId, channelId, before?, limit?)",
      ),
      catalogAction(
        "spaces",
        "thread_read",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          threadRootId: { type: "string" },
          before: { type: ["string", "number"] },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.readThread(
              str(input, "threadRootId"),
              {
                channelId: optStr(input, "channelId"),
                before:
                  typeof input.before === "string" || typeof input.before === "number"
                    ? input.before
                    : undefined,
                limit: optNum(input, "limit"),
              },
            ),
          ),
        "(spaceId, threadRootId, before?, limit?)",
      ),
      catalogAction(
        "spaces",
        "messages_search",
        {
          spaceId: { type: "string" },
          query: { type: "string" },
          channelId: { type: "string" },
          cursor: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.searchMessages(
              str(input, "query"),
              {
                channelId: optStr(input, "channelId"),
                cursor: optStr(input, "cursor"),
                limit: optNum(input, "limit"),
              },
            ),
          ),
        "(spaceId, query)",
      ),
      catalogAction(
        "spaces",
        "message_send",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          text: { type: "string" },
          replyToMessageId: { type: "string" },
          threadRootId: { type: "string" },
          mentionId: { type: "string" },
        },
        async (input, ctx) => {
          const spaceId = str(input, "spaceId");
          const channelId = str(input, "channelId");
          const text = typeof input.text === "string" ? input.text : "";
          if (!ctx.draftMessage) {
            return textResult("Open this Space in Misty to review a draft. No message was sent.", true);
          }
          if (!channelId || !text.trim() || text.length > 3000) {
            return textResult("Provide a channel and a nonempty message up to 3000 characters.", true);
          }
          await ctx.draftMessage(channelId, text, {
            spaceId,
            replyToMessageId: optStr(input, "replyToMessageId"),
            threadRootId: optStr(input, "threadRootId"),
            mentionId: optStr(input, "mentionId"),
          });
          return jsonResult({ status: "draft", sent: false, reviewRequired: true, channelId });
        },
        "(spaceId, channelId, text)",
      ),
      catalogAction(
        "spaces",
        "message_edit",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          messageId: { type: "string" },
          text: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.editMessage(
              optStr(input, "channelId") ?? "general",
              str(input, "messageId"),
              typeof input.text === "string" ? input.text : "",
            ),
          ),
        "(spaceId, messageId, text)",
      ),
      catalogAction(
        "spaces",
        "invite_create",
        {
          spaceId: { type: "string" },
          email: { type: "string" },
          username: { type: "string" },
        },
        async (input, ctx) => {
          const email = optStr(input, "email");
          const username = optStr(input, "username");
          if (!email && !username) {
            return textResult("Provide either email or username to invite someone.", true);
          }
          return jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.createInvitation({
              ...(email ? { email } : {}),
              ...(username ? { username } : {}),
            }),
          );
        },
        "(spaceId, email|username)",
      ),
      catalogAction(
        "spaces",
        "members_list",
        { spaceId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx, str(input, "spaceId")).spaces.members()),
        "(spaceId)",
      ),
      catalogAction(
        "spaces",
        "roles_list",
        { spaceId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx, str(input, "spaceId")).spaces.listRoles()),
        "(spaceId)",
      ),
      catalogAction(
        "spaces",
        "react",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          messageId: { type: "string" },
          emoji: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).spaces.reactMessage(
              optStr(input, "channelId") ?? "general",
              str(input, "messageId"),
              str(input, "emoji"),
            ),
          ),
        "(spaceId, messageId, emoji)",
      ),
      catalogAction(
        "spaces",
        "pin",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          messageId: { type: "string" },
          pinned: { type: "boolean" },
        },
        async (input, ctx) => {
          const spaceClients = requireClients(ctx, str(input, "spaceId")).spaces;
          const channelId = optStr(input, "channelId") ?? "general";
          const messageId = str(input, "messageId");
          if (input.pinned === false) {
            await spaceClients.unpinMessage(channelId, messageId);
            return jsonResult({ pinned: false, messageId });
          }
          await spaceClients.pinMessage(channelId, messageId);
          return jsonResult({ pinned: true, messageId });
        },
        "(spaceId, messageId, pinned)",
      ),
      catalogAction(
        "spaces",
        "mark_read",
        {
          spaceId: { type: "string" },
          channelId: { type: "string" },
          seq: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            (await requireClients(ctx, str(input, "spaceId")).spaces.markRead(
              str(input, "channelId"),
              optNum(input, "seq"),
            )) ?? { ok: true },
          ),
        "(spaceId, channelId, seq?)",
      ),
    ],
  };

  const library: DomainSpec<MistyToolContext> = {
    name: "library",
    description:
      "Space Library files and artifacts: browse, read, save new files or versions, rename, and restore versions.",
    actions: [
      catalogAction(
        "library",
        "list",
        {
          spaceId: { type: "string" },
          cursor: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).artifacts.list({
              cursor: optStr(input, "cursor"),
              limit: optNum(input, "limit"),
            }),
          ),
        "(spaceId, cursor?, limit?)",
      ),
      catalogAction(
        "library",
        "get",
        { spaceId: { type: "string" }, artifactId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).artifacts.get(str(input, "artifactId")),
          ),
        "(spaceId, artifactId)",
      ),
      catalogAction(
        "library",
        "read",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          version: { type: "number" },
        },
        async (input, ctx) => {
          const clients = requireClients(ctx, str(input, "spaceId"));
          const id = str(input, "artifactId");
          const [meta, bytes] = await Promise.all([
            clients.artifacts.get(id),
            clients.artifacts.content(id, optNum(input, "version")),
          ]);
          const maxBytes = 128_000;
          const truncated = bytes.byteLength > maxBytes;
          const slice = truncated ? bytes.subarray(0, maxBytes) : bytes;
          const isText =
            /^(text\/|application\/(json|xml|javascript|typescript|yaml|x-yaml|csv))/.test(
              meta.mime || "",
            ) || /\.(md|txt|json|csv|tsv|html|css|js|ts|yml|yaml|xml|svg)$/i.test(meta.name);
          if (isText) {
            return jsonResult({
              artifact: meta,
              text: new TextDecoder().decode(slice),
              truncated,
              totalBytes: bytes.byteLength,
            });
          }
          return jsonResult({
            artifact: meta,
            binary: true,
            totalBytes: bytes.byteLength,
            note: "Binary artifact; use the matching editor domain (docs/sheets/slides/notebook) or export.",
          });
        },
        "(spaceId, artifactId, version?)",
      ),
      catalogAction(
        "library",
        "save",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          name: { type: "string" },
          mime: { type: "string" },
          content: { type: "string" },
          contentBase64: { type: "string" },
          baseVersion: { type: "number" },
          notebookId: { type: "string" },
        },
        async (input, ctx) => {
          const clients = requireClients(ctx, str(input, "spaceId"));
          let bytes: Uint8Array;
          if (typeof input.contentBase64 === "string") {
            bytes = decodeBase64Bytes(input.contentBase64);
          } else if (typeof input.content === "string") {
            bytes = new TextEncoder().encode(input.content);
          } else {
            return textResult("Provide content or contentBase64 to save a file to the Library.", true);
          }
          const existingId = optStr(input, "artifactId");
          const saved = existingId
            ? await clients.artifacts.saveVersion(existingId, bytes, {
                baseVersion: optNum(input, "baseVersion"),
              })
            : await clients.artifacts.create({
                name: str(input, "name"),
                mime: optStr(input, "mime"),
                notebookId: optStr(input, "notebookId"),
                bytes,
              });
          return jsonResult(saved);
        },
        "(spaceId, name, content|contentBase64, notebookId?)",
      ),
      catalogAction(
        "library",
        "rename",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          name: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).artifacts.rename(
              str(input, "artifactId"),
              str(input, "name"),
            ),
          ),
        "(spaceId, artifactId, name)",
      ),
      catalogAction(
        "library",
        "versions_list",
        { spaceId: { type: "string" }, artifactId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).artifacts.listVersions(
              str(input, "artifactId"),
            ),
          ),
        "(spaceId, artifactId)",
      ),
      catalogAction(
        "library",
        "version_restore",
        {
          spaceId: { type: "string" },
          artifactId: { type: "string" },
          version: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).artifacts.restoreVersion(
              str(input, "artifactId"),
              Number(input.version),
            ),
          ),
        "(spaceId, artifactId, version)",
      ),
    ],
  };

  return [spaces, library, createTeamDomain()];
}
