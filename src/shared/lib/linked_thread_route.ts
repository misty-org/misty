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
