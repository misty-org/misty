import { create } from "zustand";
import { client } from "./account_store";
import type { ServerAlert } from "./account_types";

const lookAgainMs = 5 * 60_000;

/** What the server found wrong with itself. It tells only whoever runs it. */
export const useServerAlerts = create<{ alerts: ServerAlert[] }>(() => ({ alerts: [] }));

/** One name for the problems there are now, so a new one is told and an old one isn't told twice. */
export const alertsKey = (alerts: ServerAlert[]) => alerts.map(({ probe, openedAt }) => `${probe}:${openedAt}`).join("|");

export const alertsMessage = (alerts: ServerAlert[]) =>
  `Your server needs a look. ${alerts.map(({ title, detail }) => `${title}. ${detail}`).join(" ")} Each clears here once the server checks it is fixed.`;

/** Asks every five minutes until the answer is called. */
export function watchServer() {
  let active = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const look = async () => {
    // One that can't be reached now keeps what it said last.
    const alerts = await client.serverAlerts().catch(() => undefined);
    if (!active) return;
    if (alerts) useServerAlerts.setState({ alerts });
    timer = setTimeout(() => void look(), lookAgainMs);
  };
  void look();
  return () => {
    active = false;
    clearTimeout(timer);
    useServerAlerts.setState({ alerts: [] });
  };
}
