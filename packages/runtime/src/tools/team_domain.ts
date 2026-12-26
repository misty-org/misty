import {
  catalogAction,
  optBool,
  optNum,
  optStr,
  requireClients,
  str,
  text,
  textOrNull,
} from "./catalog_action.js";
import type { MistyToolContext } from "./domains.js";
import { projectActions } from "./project_tools.js";
import { jsonResult, textResult, type DomainSpec } from "./router.js";

const TASK_STATUS = {
  type: "string",
  enum: ["triage", "backlog", "todo", "in_progress", "in_review", "done", "canceled"],
};
const RELATION_KINDS = ["blocks", "blocked_by", "related", "duplicate", "duplicated_by"];

export function createTeamDomain(): DomainSpec<MistyToolContext> {
  return {
    name: "teams",
    description:
      "The teams of a Space, their tasks, and the projects teams share: browse, search, create, update, archive, setup, comments, labels, links and relations. A project is a piece of work with an end.",
    actions: [
      catalogAction(
        "teams",
        "list",
        { spaceId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(await requireClients(ctx, str(input, "spaceId")).teams.list()),
        "(spaceId)",
      ),
      catalogAction(
        "teams",
        "get",
        { spaceId: { type: "string" }, teamId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.get(str(input, "teamId")),
          ),
        "(spaceId, teamId)",
      ),
      catalogAction(
        "teams",
        "create",
        {
          spaceId: { type: "string" },
          name: { type: "string" },
          key: { type: "string" },
          description: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.create({
              name: str(input, "name"),
              key: optStr(input, "key"),
              description: text(input, "description"),
            }),
          ),
        "(spaceId, name)",
      ),
      catalogAction(
        "teams",
        "update",
        {
          spaceId: { type: "string" },
          teamId: { type: "string" },
          name: { type: "string" },
          archived: { type: "boolean" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.update(str(input, "teamId"), {
              name: optStr(input, "name"),
              archived: optBool(input, "archived"),
            }),
          ),
        "(spaceId, teamId)",
      ),
      catalogAction(
        "teams",
        "setup_get",
        { spaceId: { type: "string" }, teamId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.getSetup(str(input, "teamId")),
          ),
        "(spaceId, teamId)",
      ),
      catalogAction(
        "teams",
        "setup_update",
        {
          spaceId: { type: "string" },
          teamId: { type: "string" },
          columns: { type: "array", items: { type: "object" } },
          fields: { type: "array", items: { type: "object" } },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.updateSetup(
              str(input, "teamId"),
              {
                ...(Array.isArray(input.columns) ? { columns: input.columns } : {}),
                ...(Array.isArray(input.fields) ? { fields: input.fields } : {}),
              },
            ),
          ),
        "(spaceId, teamId)",
      ),
      catalogAction(
        "teams",
        "task_list",
        {
          spaceId: { type: "string" },
          teamId: { type: "string" },
          projectId: { type: "string" },
          cycleId: { type: "string" },
          status: TASK_STATUS,
          assigneeUserId: { type: "string" },
          cursor: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.listTasks({
              teamId: optStr(input, "teamId"),
              projectId: optStr(input, "projectId"),
              cycleId: optStr(input, "cycleId"),
              status: optStr(input, "status"),
              assigneeUserId: optStr(input, "assigneeUserId"),
              cursor: optStr(input, "cursor"),
              limit: optNum(input, "limit"),
            }),
          ),
        "(spaceId, teamId?)",
      ),
      catalogAction(
        "teams",
        "task_get",
        { spaceId: { type: "string" }, taskId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.getTask(str(input, "taskId")),
          ),
        "(spaceId, taskId)",
      ),
      catalogAction(
        "teams",
        "task_search",
        {
          spaceId: { type: "string" },
          query: { type: "string" },
          teamId: { type: "string" },
          limit: { type: "number" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.searchTasks(
              str(input, "query"),
              {
                teamId: optStr(input, "teamId"),
                limit: optNum(input, "limit"),
              },
            ),
          ),
        "(spaceId, query)",
      ),
      catalogAction(
        "teams",
        "task_create",
        {
          spaceId: { type: "string" },
          teamId: { type: "string" },
          title: { type: "string" },
          description: { type: "string" },
          status: TASK_STATUS,
          priority: { type: "string" },
          assigneeUserId: { type: "string" },
          dueOn: { type: "string" },
          columnId: { type: "string" },
          parentTaskId: { type: "string" },
          projectId: { type: "string" },
          milestoneId: { type: "string" },
          cycleId: { type: "string" },
          estimate: { type: "number" },
          requestId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.createTask({
              teamId: str(input, "teamId"),
              title: str(input, "title"),
              description: text(input, "description"),
              status: optStr(input, "status"),
              priority: optStr(input, "priority"),
              assigneeUserId: optStr(input, "assigneeUserId"),
              dueOn: optStr(input, "dueOn"),
              columnId: optStr(input, "columnId"),
              parentTaskId: optStr(input, "parentTaskId"),
              projectId: optStr(input, "projectId"),
              milestoneId: optStr(input, "milestoneId"),
              cycleId: optStr(input, "cycleId"),
              estimate: optNum(input, "estimate"),
              requestId: optStr(input, "requestId"),
            }),
          ),
        "(spaceId, teamId, title)",
      ),
      catalogAction(
        "teams",
        "task_update",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          revision: { type: "number" },
          title: { type: "string" },
          description: { type: "string" },
          status: TASK_STATUS,
          priority: { type: "string" },
          assigneeUserId: { type: ["string", "null"] },
          dueOn: { type: ["string", "null"] },
          columnId: { type: ["string", "null"] },
          projectId: { type: ["string", "null"] },
          milestoneId: { type: ["string", "null"] },
          cycleId: { type: ["string", "null"] },
          estimate: { type: ["number", "null"] },
          archived: { type: "boolean" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.updateTask(
              str(input, "taskId"),
              {
                revision: optNum(input, "revision"),
                title: text(input, "title"),
                description: text(input, "description"),
                status: text(input, "status"),
                priority: text(input, "priority"),
                assigneeUserId: textOrNull(input, "assigneeUserId"),
                dueOn: textOrNull(input, "dueOn"),
                columnId: textOrNull(input, "columnId"),
                projectId: textOrNull(input, "projectId"),
                milestoneId: textOrNull(input, "milestoneId"),
                cycleId: textOrNull(input, "cycleId"),
                estimate: input.estimate === null ? null : optNum(input, "estimate"),
                archived: optBool(input, "archived"),
              },
            ),
          ),
        "(spaceId, taskId, ...)",
      ),
      catalogAction(
        "teams",
        "task_move",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          columnId: { type: "string" },
          rank: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.moveTask(str(input, "taskId"), {
              columnId: optStr(input, "columnId"),
              rank: optStr(input, "rank"),
            }),
          ),
        "(spaceId, taskId, columnId?, rank?)",
      ),
      catalogAction(
        "teams",
        "task_duplicate",
        { spaceId: { type: "string" }, taskId: { type: "string" } },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.duplicateTask(
              str(input, "taskId"),
            ),
          ),
        "(spaceId, taskId)",
      ),
      catalogAction(
        "teams",
        "task_comment_add",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          body: { type: "string" },
          requestId: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.addComment(
              str(input, "taskId"),
              text(input, "body") ?? "",
              optStr(input, "requestId"),
            ),
          ),
        "(spaceId, taskId, body)",
      ),
      catalogAction(
        "teams",
        "task_link_add",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          url: { type: "string" },
          title: { type: "string" },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.addLink(str(input, "taskId"), {
              url: str(input, "url"),
              title: optStr(input, "title"),
            }),
          ),
        "(spaceId, taskId, url)",
      ),
      catalogAction(
        "teams",
        "task_relation_add",
        {
          spaceId: { type: "string" },
          taskId: { type: "string" },
          relatedTaskId: { type: "string" },
          kind: { type: "string", enum: RELATION_KINDS },
        },
        async (input, ctx) =>
          jsonResult(
            await requireClients(ctx, str(input, "spaceId")).teams.addRelation(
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
        "teams",
        "label_manage",
        {
          spaceId: { type: "string" },
          teamId: { type: "string" },
          op: { type: "string", enum: ["create", "update", "delete"] },
          labelId: { type: "string" },
          name: { type: "string" },
          tone: { type: "number" },
        },
        async (input, ctx) => {
          const teams = requireClients(ctx, str(input, "spaceId")).teams;
          const op = str(input, "op");
          if (op === "create") {
            const name = optStr(input, "name");
            if (!name) return textResult("Creating a label requires name.", true);
            return jsonResult(await teams.createLabel({ name, tone: optNum(input, "tone") }));
          }
          if (op === "update") {
            const labelId = optStr(input, "labelId");
            if (!labelId) return textResult("Updating a label requires labelId.", true);
            return jsonResult(
              await teams.updateLabel(labelId, {
                name: optStr(input, "name"),
                tone: optNum(input, "tone"),
              }),
            );
          }
          const labelId = optStr(input, "labelId");
          if (!labelId) return textResult("Deleting a label requires labelId.", true);
          await teams.deleteLabel(labelId);
          return textResult("Deleted label.");
        },
        "(spaceId, op, ...)",
      ),
      ...projectActions(),
    ],
  };
}
