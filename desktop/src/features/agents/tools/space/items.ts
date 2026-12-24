import type { LocalToolHandler, LocalToolRequest } from "@/features/agents/tools/host";
import { readRoute, refuse, rewordRefusal, segment, spacePath, writeRoute } from "./api";
import { onlyFields, text } from "./args";
import { namedSpace, type SpaceRow } from "./routing";

const RENAME_KINDS = ["thread"] as const;

const threadPath = (space: SpaceRow, id: string) =>
  spacePath(space.id, `/conversations/${segment(id)}`);

async function threadTitle(request: LocalToolRequest, space: SpaceRow, id: string) {
  const { conversations } = await readRoute<{ conversations: { id: string; title: string }[] }>(
    request,
    spacePath(space.id, "/conversations"),
  );
  return conversations.find((thread) => thread.id === id)?.title;
}

const renameItem: LocalToolHandler = async (request) => {
  onlyFields(request.input, ["kind", "id", "name", "space"]);
  const kind = text(request.input, "kind", { required: true, allowed: RENAME_KINDS });
  const id = text(request.input, "id", { required: true, min: 1, max: 200 }).trim();
  const name = text(request.input, "name", { required: true, min: 1, max: 200 }).trim();
  const missing = `no ${kind} ${id} that you can rename`;
  const anyRefusal = () => missing;
  const space = await namedSpace(request);
  const title = await rewordRefusal(() => threadTitle(request, space, id), anyRefusal);
  if (title === undefined) throw refuse(missing);
  const thread = await rewordRefusal(
    () =>
      writeRoute<{ id: string; title: string }>(request, threadPath(space, id), "PATCH", {
        title: name,
      }),
    anyRefusal,
  );
  return { renamed: "thread", id: thread.id, name: thread.title };
};

/** Permanent item deletes are never exposed as agent tools. */
export const itemTools: Record<string, LocalToolHandler> = {
  "item.rename": renameItem,
};
