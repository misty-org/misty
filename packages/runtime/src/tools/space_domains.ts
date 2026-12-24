import type { DirectSpaceClients } from "../api_client.js";
import type { ToolResult } from "../standard.js";
import { requireCatalogAction } from "./catalog.js";
import type { MistyToolContext } from "./domains.js";
import { jsonResult, textResult, type DomainAction, type DomainSpec } from "./router.js";

const str = (input: Record<string, unknown>, key: string): string => String(input[key] ?? "").trim();
const optStr = (input: Record<string, unknown>, key: string): string | undefined =>
  typeof input[key] === "string" && input[key].trim() ? input[key].trim() : undefined;
const optNum = (input: Record<string, unknown>, key: string): number | undefined =>
  typeof input[key] === "number" && Number.isFinite(input[key]) ? input[key] : undefined;

function requireClients(ctx: MistyToolContext, spaceId?: string): DirectSpaceClients {
  if (!ctx.clients) throw new Error("No Misty server connection is configured for this tool call.");
  if (spaceId && ctx.clients.forSpace) return ctx.clients.forSpace(spaceId);
  return ctx.clients;
}

function catalogAction(
  domain: string,
  name: string,
  properties: Record<string, unknown>,
  execute: (input: Record<string, unknown>, ctx: MistyToolContext) => Promise<ToolResult> | ToolResult,
  signature?: string,
): DomainAction<MistyToolContext> {
  const spec = requireCatalogAction(domain, name);
  return {
    name,
    summary: spec.summary,
    ...(signature ? { signature } : {}),
    ...(spec.safety === "read" ? { readOnly: true } : {}),
    safety: spec.safety,
    inputSchema: {
      type: "object",
      properties,
      required: [...spec.required_fields],
      additionalProperties: false,
    },
    execute,
  };
}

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
            note: "Binary artifact; use the matching editor domain (docs/sheets/slides/canvas) or export.",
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
                bytes,
              });
          return jsonResult(saved);
        },
        "(spaceId, name, content|contentBase64)",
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

  const projects: DomainSpec<MistyToolContext> = {
    name: "projects",
    description:
      "Space projects and tasks: browse, search, create, update, archive, workflow setup, comments, labels, links, and relations.",
    actions: [
      catalogAction(
        "projects",
        "list",
        { spaceId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx, str(input, "spaceId")).projects.list()),
        "(spaceId)",
      ),
      catalogAction(
        "projects",
        "get",
        { spaceId: { type: "string" }, projectId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.get(str(input, "projectId")),
          ),
        "(spaceId, projectId)",
      ),
      catalogAction(
        "projects",
        "create",
        {
          spaceId: { type: "string" },
          name: { type: "string" },
          key: { type: "string" },
          description: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.create({
              name: str(input, "name"),
              key: optStr(input, "key"),
              description: typeof input.description === "string" ? input.description : undefined,
            }),
          ),
        "(spaceId, name)",
      ),
      catalogAction(
        "projects",
        "update",
        {
          spaceId: { type: "string" },
          projectId: { type: "string" },
          name: { type: "string" },
          archived: { type: "boolean" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.update(
              str(input, "projectId"),
              {
                name: optStr(input, "name"),
                archived: typeof input.archived === "boolean" ? input.archived : undefined,
              },
            ),
          ),
        "(spaceId, projectId)",
      ),
      catalogAction(
        "projects",
        "setup_get",
        { spaceId: { type: "string" }, projectId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.getSetup(
              str(input, "projectId"),
            ),
          ),
        "(spaceId, projectId)",
      ),
      catalogAction(
        "projects",
        "setup_update",
        {
          spaceId: { type: "string" },
          projectId: { type: "string" },
          columns: { type: "array", items: { type: "object" } },
          fields: { type: "array", items: { type: "object" } },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.updateSetup(
              str(input, "projectId"),
              {
                ...(Array.isArray(input.columns) ? { columns: input.columns } : {}),
                ...(Array.isArray(input.fields) ? { fields: input.fields } : {}),
              },
            ),
          ),
        "(spaceId, projectId)",
      ),
      catalogAction(
        "projects",
        "task_list",
        {
          spaceId: { type: "string" },
          projectId: { type: "string" },
          status: { type: "string" },
          assigneeUserId: { type: "string" },
          cursor: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.listTasks({
              projectId: optStr(input, "projectId"),
              status: optStr(input, "status"),
              assigneeUserId: optStr(input, "assigneeUserId"),
              cursor: optStr(input, "cursor"),
              limit: optNum(input, "limit"),
            }),
          ),
        "(spaceId, projectId?)",
      ),
      catalogAction(
        "projects",
        "task_get",
        { spaceId: { type: "string" }, taskId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.getTask(str(input, "taskId")),
          ),
        "(spaceId, taskId)",
      ),
      catalogAction(
        "projects",
        "task_search",
        {
          spaceId: { type: "string" },
          query: { type: "string" },
          projectId: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.searchTasks(
              str(input, "query"),
              {
                projectId: optStr(input, "projectId"),
                limit: optNum(input, "limit"),
              },
            ),
          ),
        "(spaceId, query)",
      ),
      catalogAction(
        "projects",
        "task_create",
        {
          spaceId: { type: "string" },
          projectId: { type: "string" },
          title: { type: "string" },
          description: { type: "string" },
          status: { type: "string" },
          priority: { type: "string" },
          assigneeUserId: { type: "string" },
          dueOn: { type: "string" },
          columnId: { type: "string" },
          parentTaskId: { type: "string" },
          requestId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.createTask({
              projectId: str(input, "projectId"),
              title: str(input, "title"),
              description: typeof input.description === "string" ? input.description : undefined,
              status: optStr(input, "status"),
              priority: optStr(input, "priority"),
              assigneeUserId: optStr(input, "assigneeUserId"),
              dueOn: optStr(input, "dueOn"),
              columnId: optStr(input, "columnId"),
              parentTaskId: optStr(input, "parentTaskId"),
              requestId: optStr(input, "requestId"),
            }),
          ),
        "(spaceId, projectId, title)",
      ),
      catalogAction(
        "projects",
        "task_update",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          revision: { type: "number" },
          title: { type: "string" },
          description: { type: "string" },
          status: { type: "string" },
          priority: { type: "string" },
          assigneeUserId: { type: ["string", "null"] },
          dueOn: { type: ["string", "null"] },
          columnId: { type: ["string", "null"] },
          archived: { type: "boolean" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.updateTask(
              str(input, "taskId"),
              {
                revision: optNum(input, "revision"),
                title: typeof input.title === "string" ? input.title : undefined,
                description: typeof input.description === "string" ? input.description : undefined,
                status: typeof input.status === "string" ? input.status : undefined,
                priority: typeof input.priority === "string" ? input.priority : undefined,
                assigneeUserId:
                  input.assigneeUserId === null || typeof input.assigneeUserId === "string"
                    ? (input.assigneeUserId as string | null)
                    : undefined,
                dueOn:
                  input.dueOn === null || typeof input.dueOn === "string"
                    ? (input.dueOn as string | null)
                    : undefined,
                columnId:
                  input.columnId === null || typeof input.columnId === "string"
                    ? (input.columnId as string | null)
                    : undefined,
                archived: typeof input.archived === "boolean" ? input.archived : undefined,
              },
            ),
          ),
        "(spaceId, taskId, ...)",
      ),
      catalogAction(
        "projects",
        "task_move",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          columnId: { type: "string" },
          rank: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.moveTask(str(input, "taskId"), {
              columnId: optStr(input, "columnId"),
              rank: optStr(input, "rank"),
            }),
          ),
        "(spaceId, taskId, columnId?, rank?)",
      ),
      catalogAction(
        "projects",
        "task_duplicate",
        { spaceId: { type: "string" }, taskId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.duplicateTask(
              str(input, "taskId"),
            ),
          ),
        "(spaceId, taskId)",
      ),
      catalogAction(
        "projects",
        "task_comment_add",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          body: { type: "string" },
          requestId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.addComment(
              str(input, "taskId"),
              typeof input.body === "string" ? input.body : "",
              optStr(input, "requestId"),
            ),
          ),
        "(spaceId, taskId, body)",
      ),
      catalogAction(
        "projects",
        "task_link_add",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          url: { type: "string" },
          title: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.addLink(str(input, "taskId"), {
              url: str(input, "url"),
              title: optStr(input, "title"),
            }),
          ),
        "(spaceId, taskId, url)",
      ),
      catalogAction(
        "projects",
        "task_relation_add",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          relatedTaskId: { type: "string" },
          kind: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).projects.addRelation(
              str(input, "taskId"),
              {
                relatedTaskId: str(input, "relatedTaskId"),
                kind: str(input, "kind"),
              },
            ),
          ),
        "(spaceId, taskId, relatedTaskId, kind)",
      ),
      catalogAction(
        "projects",
        "label_manage",
        {
          spaceId: { type: "string" },
          projectId: { type: "string" },
          op: { type: "string", enum: ["create", "update", "delete"] },
          labelId: { type: "string" },
          name: { type: "string" },
          tone: { type: "number" },
        },
        async (input, ctx) => {
          const projectClients = requireClients(ctx, str(input, "spaceId")).projects;
          const op = str(input, "op");
          if (op === "create") {
            const name = optStr(input, "name");
            if (!name) return textResult("Creating a label requires name.", true);
            return jsonResult(
              await projectClients.createLabel({ name, tone: optNum(input, "tone") }),
            );
          }
          if (op === "update") {
            const labelId = optStr(input, "labelId");
            if (!labelId) return textResult("Updating a label requires labelId.", true);
            return jsonResult(
              await projectClients.updateLabel(labelId, {
                name: optStr(input, "name"),
                tone: optNum(input, "tone"),
              }),
            );
          }
          const labelId = optStr(input, "labelId");
          if (!labelId) return textResult("Deleting a label requires labelId.", true);
          await projectClients.deleteLabel(labelId);
          return textResult("Deleted label.");
        },
        "(spaceId, op, ...)",
      ),
    ],
  };

  return [spaces, library, projects];
}
