import type { OwnerBotMention, ServerBot } from "@misty/work/bots/bots_api";
import { mentions, serverBots } from "./sample_bots";
import { ownMemory, spaceMemory } from "./sample_memory";
import { now, refuse, type Body, type Route } from "./sample_route";
import { searchRoutes } from "./sample_search";
import { spaceRoutes } from "./sample_spaces";
import { taskRoutes } from "./sample_tasks";
import { voiceRoutes } from "./sample_voice";
import { syncedWorkspaces } from "./sample_workspaces";

// An invented server that answers like Misty's does. Delete this file when the real client lands.

const routes: Route[] = [
  ...searchRoutes,
  ...spaceRoutes,
  ...taskRoutes,
  ...voiceRoutes,
  ["GET", /^\/me\/work-sync$/, () => ({ revision: 1, workspaces: syncedWorkspaces })],
  ["GET", /^\/me\/bots$/, () => ({ bots: serverBots })],
  ["PUT", /^\/me\/bots$/, ({ expected_revision, archived, ...fields }) => {
    const change = fields as unknown as ServerBot;
    const known = serverBots.find((bot) => bot.id === change.id);
    if ((known?.revision ?? 0) !== expected_revision) throw refuse("This Bot was changed on another device.", 409);
    const saved: ServerBot = { ...known, ...change, created_at: known?.created_at ?? now(), updated_at: now(), revision: expected_revision + 1, archived_at: archived ? now() : null };
    if (known) Object.assign(known, saved);
    else serverBots.push(saved);
    return saved;
  }],
  ["GET", /^\/me\/bots\/([^/]+)\/mentions$/, (_, bot) => ({ mentions: mentions.filter((item) => item.bot_id === bot) })],
  ["PATCH", /^\/me\/bots\/[^/]+\/mentions\/([^/]+)$/, ({ status, draft_body }, id) => change(id, { ...(status ? { status } : { status: "draft_ready" }), ...(draft_body === undefined ? {} : { draft_body }) })],
  ["POST", /^\/me\/bots\/[^/]+\/mentions\/([^/]+)\/publish$/, ({ body }, id) => ({ mention: change(id, { status: "published", draft_body: body }), message: {} })],
  ["PUT", /^\/me\/sessions\/current\/push\/(filter|seen)$/, () => ({})],
  ["GET", /^\/me\/memory$/, () => ({ items: ownMemory })],
  ["POST", /^\/me\/memory$/, (body) => remember(ownMemory, { server_id: "sample", owner_user_id: "me", visibility: "private", source_ref: "", ...body })],
  ["PATCH", /^\/me\/memory\/([^/]+)$/, (body, id) => rewrite(ownMemory, id, body)],
  ["DELETE", /^\/me\/memory\/([^/]+)$/, (_, id) => forget(ownMemory, id)],
  ["GET", /^\/spaces\/([^/]+)\/memory-publications$/, (_, space) => ({ items: spaceMemory.filter((item) => item.space_id === space) })],
  ["POST", /^\/spaces\/([^/]+)\/memory-publications$/, (body, space) => remember(spaceMemory, { server_id: "sample", space_id: space, published_by: "me", source_ref: "", ...body })],
  ["PATCH", /^\/spaces\/[^/]+\/memory-publications\/([^/]+)$/, (body, id) => rewrite(spaceMemory, id, body)],
  ["DELETE", /^\/spaces\/[^/]+\/memory-publications\/([^/]+)$/, (_, id) => forget(spaceMemory, id)],
];

type Kept = { id: string; revision: number };
function remember<Item extends Kept>(list: Item[], fields: object) {
  const item = { id: `mem-${Date.now()}`, created_at: now(), updated_at: now(), revision: 1, ...fields } as unknown as Item;
  list.unshift(item);
  return item;
}
function rewrite<Item extends Kept>(list: Item[], id: string | undefined, { expected_revision, supersede: _, ...fields }: Body) {
  const item = list.find((each) => each.id === id);
  if (!item) throw refuse("This memory no longer exists.", 404);
  if (item.revision !== expected_revision) throw refuse("This memory changed on another device. Open it again.", 409);
  return Object.assign(item, fields, { revision: item.revision + 1, updated_at: now() });
}
function forget(list: Kept[], id: string | undefined) {
  const at = list.findIndex((each) => each.id === id);
  if (at >= 0) list.splice(at, 1);
  return {};
}

function change(id: string | undefined, edit: Partial<OwnerBotMention>) {
  const mention = mentions.find((item) => item.id === id);
  if (!mention) throw refuse("That mention no longer exists.", 404);
  return Object.assign(mention, edit, { revision: mention.revision + 1, updated_at: now() });
}

export async function sampleServer<T>(path: string, init: { method?: string; body?: string | Uint8Array<ArrayBuffer> } = {}): Promise<T> {
  await new Promise((done) => setTimeout(done, 300));
  for (const [method, pattern, answer] of routes) {
    const [match, ...parts] = pattern.exec(path) ?? [];
    if (match && method === (init.method ?? "GET"))
      return JSON.parse(JSON.stringify(answer(typeof init.body === "string" ? JSON.parse(init.body) : {}, ...parts))) as T;
  }
  throw refuse(`The samples can’t answer ${path}.`, 404);
}
