// T3 linked thread navigation (3230a8a3, MIT). Misty references a thread
// already authorized on the current server. A link never identifies a host,
// transports a credential or asks the recipient to connect to another device.
export type LinkedThread = {
  spaceId: string;
  channelId: string;
  threadId: string;
  owner: string;
};

type ThreadIds = Omit<LinkedThread, "owner">;
const identifier = /^[A-Za-z0-9_:-]{1,256}$/;
const valid = ({ spaceId, channelId, threadId }: ThreadIds) =>
  [spaceId, channelId, threadId].every((id) => identifier.test(id));

// Accidental cross-account opens must fail even if both users can read
// the same Space. This is a routing check only. Every page still needs ACLs.
export async function linkedThreadFor(account: string, ids: ThreadIds): Promise<LinkedThread> {
  if (!account || !valid(ids)) throw new Error("Invalid thread reference");
  const bytes = new TextEncoder().encode(
    JSON.stringify(["misty.linked.v1", account, ids.spaceId, ids.channelId, ids.threadId]),
  );
  const digest = await crypto.subtle.digest("SHA-256", bytes);
  const owner = Array.from(new Uint8Array(digest), (n) => n.toString(16).padStart(2, "0")).join("");
  return { ...ids, owner };
}

export const linkedThreadPath = (target: LinkedThread) =>
  `/spaces/${encodeURIComponent(target.spaceId)}/agent-threads?` +
  new URLSearchParams({ linked: target.channelId, thread: target.threadId, owner: target.owner });

export const linkedThreadLink = (target: LinkedThread) =>
  `misty://linked/${target.spaceId}/${target.channelId}/${target.threadId}?owner=${target.owner}`;

export function linkedThreadFromLink(raw: string): LinkedThread | null {
  const match = /^misty:\/\/linked\/([^/]+)\/([^/]+)\/([^/?]+)\?owner=([a-f0-9]{64})$/.exec(raw);
  if (!match) return null;
  const target = {
    spaceId: match[1]!,
    channelId: match[2]!,
    threadId: match[3]!,
    owner: match[4]!,
  };
  return valid(target) && linkedThreadLink(target) === raw ? target : null;
}

export function linkedThreadFromPath(spaceId: string, route: string): LinkedThread | null {
  const params = new URLSearchParams(route.split("?")[1]);
  const channelId = params.get("linked");
  const threadId = params.get("thread");
  const owner = params.get("owner");
  if (!channelId || !threadId || !owner || !/^[a-f0-9]{64}$/.test(owner)) return null;
  const target = { spaceId, channelId, threadId, owner };
  return valid(target) && linkedThreadPath(target) === route ? target : null;
}
