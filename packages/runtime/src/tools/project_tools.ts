import { PROJECT_HEALTHS, PROJECT_STATUSES } from "../api_client_projects.js";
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
import { jsonResult, type DomainAction } from "./router.js";

const STRING = { type: "string" };
const STRING_OR_NULL = { type: ["string", "null"] };
const STRINGS = { type: "array", items: STRING };
const STATUS = { type: "string", enum: PROJECT_STATUSES };

const strings = (value: unknown): string[] =>
  Array.isArray(value) ? value.map((item) => String(item).trim()).filter(Boolean) : [];

/** The tools for projects: a piece of work with an end that one or more teams share. */
export function projectActions(): DomainAction<MistyToolContext>[] {
  return [
    catalogAction(
      "teams",
      "project_list",
      { spaceId: STRING },
      async (input, ctx) =>
        jsonResult(await requireClients(ctx, str(input, "spaceId")).projects.list()),
      "(spaceId)",
    ),
    catalogAction(
      "teams",
      "project_get",
      { spaceId: STRING, projectId: STRING },
      async (input, ctx) =>
        jsonResult(
          await requireClients(ctx, str(input, "spaceId")).projects.get(str(input, "projectId")),
        ),
      "(spaceId, projectId)",
    ),
    catalogAction(
      "teams",
      "project_create",
      {
        spaceId: STRING,
        name: STRING,
        teamIds: STRINGS,
        summary: STRING,
        description: STRING,
        status: STATUS,
        priority: STRING,
        leadUserId: STRING,
        startOn: STRING,
        targetOn: STRING,
      },
      async (input, ctx) =>
        jsonResult(
          await requireClients(ctx, str(input, "spaceId")).projects.create({
            name: str(input, "name"),
            teamIds: strings(input.teamIds),
            summary: text(input, "summary"),
            description: text(input, "description"),
            status: optStr(input, "status"),
            priority: optStr(input, "priority"),
            leadUserId: optStr(input, "leadUserId"),
            startOn: optStr(input, "startOn"),
            targetOn: optStr(input, "targetOn"),
          }),
        ),
      "(spaceId, name, teamIds, ...)",
    ),
    catalogAction(
      "teams",
      "project_update",
      {
        spaceId: STRING,
        projectId: STRING,
        revision: { type: "number" },
        name: STRING,
        teamIds: STRINGS,
        summary: STRING,
        description: STRING,
        status: STATUS,
        priority: STRING,
        leadUserId: STRING_OR_NULL,
        startOn: STRING_OR_NULL,
        targetOn: STRING_OR_NULL,
        archived: { type: "boolean" },
      },
      async (input, ctx) =>
        jsonResult(
          await requireClients(ctx, str(input, "spaceId")).projects.update(
            str(input, "projectId"),
            {
              revision: optNum(input, "revision"),
              name: optStr(input, "name"),
              teamIds: input.teamIds === undefined ? undefined : strings(input.teamIds),
              summary: text(input, "summary"),
              description: text(input, "description"),
              status: optStr(input, "status"),
              priority: optStr(input, "priority"),
              leadUserId: textOrNull(input, "leadUserId"),
              startOn: textOrNull(input, "startOn"),
              targetOn: textOrNull(input, "targetOn"),
              archived: optBool(input, "archived"),
            },
          ),
        ),
      "(spaceId, projectId, ...)",
    ),
    catalogAction(
      "teams",
      "project_update_add",
      {
        spaceId: STRING,
        projectId: STRING,
        health: { type: "string", enum: PROJECT_HEALTHS },
        body: STRING,
      },
      async (input, ctx) =>
        jsonResult(
          await requireClients(ctx, str(input, "spaceId")).projects.addUpdate(
            str(input, "projectId"),
            { health: str(input, "health"), body: text(input, "body") ?? "" },
          ),
        ),
      "(spaceId, projectId, health, body)",
    ),
  ];
}
