import { refuse, type Route } from "./sample_route";

// Who is in the invented voice channels, told as the server tells it. Delete this file when the real client lands.

const inside: Record<string, Record<string, string[]>> = {
  harbor: { lounge: ["priya", "lena", "marcus", "ana"], standup: [] },
  trail: { "trail-carpool": [] },
};
let tell: ((message: Record<string, unknown>) => void) | undefined;

export const listenToSampleVoice = (listener: (message: Record<string, unknown>) => void) => {
  tell = listener;
};

const say = (space: string) =>
  tell?.({ type: "voice", space_id: space, channels: Object.entries(inside[space] ?? {}).map(([id, people]) => ({ channel_id: id, people: people.map((user_id) => ({ user_id })) })) });

export function sendSampleVoice({ type, space_id, channel_id }: Record<string, unknown>) {
  const space = String(space_id);
  setTimeout(() => {
    if (type === "voice") {
      const channels = (inside[space] ??= {});
      for (const id of Object.keys(channels)) channels[id] = channels[id]!.filter((person) => person !== "me");
      if (channel_id) (channels[String(channel_id)] ??= []).push("me");
    }
    say(space);
  }, 200);
}

/** Takes someone out of a channel, as a moderator does. */
export function removeFromSample(space: string, channel: string, person: string) {
  const channels = (inside[space] ??= {});
  channels[channel] = (channels[channel] ?? []).filter((id) => id !== person);
  say(space);
}

/** A LiveKit server to try real calls on, with a token for one of its rooms. The rest of the app stays invented. */
export const callServer = process.env.EXPO_PUBLIC_CALL_SERVER;
const callToken = process.env.EXPO_PUBLIC_CALL_TOKEN;

export const voiceRoutes: Route[] = [
  ["GET", /^\/calls\/config$/, () => ({ enabled: true, url: "", max_people: 8 })],
  ["POST", /^\/calls\/([^/]+)\/token$/, (_, room) => ({ token: callToken ?? "sample", url: callServer ?? "sample", room: decodeURIComponent(room ?? "") })],
  ["POST", /^\/calls\/([^/]+)\/moderate$/, ({ action, person }, room) => {
    const [, space, , channel] = decodeURIComponent(room ?? "").split(":");
    if (!space || !channel) throw refuse("That call is over.", 404);
    if (action === "remove") removeFromSample(space, channel, String(person));
    return {};
  }],
];
