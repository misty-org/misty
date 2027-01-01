import { create } from "zustand";
import { persist } from "zustand/middleware";
import { say } from "@/features/settings/notices/passing";
import { expo } from "../../app.json";
import { keptOnPhone } from "./kept";

/** What came with each version, the latest first. A new version adds its notes here, in Markdown. */
export const releases: readonly { version: string; notes: string }[] = [
  {
    version: "0.1.0",
    notes: `The first Misty for phones.

### Work with your agents
- Start, follow, steer and stop agents on your own computers, and hear when one needs you.
- Read what changed, commit it, and review pull requests.
- Open files, terminals and whole projects of a computer that is on.

### Your Spaces
- Chat in channels, groups and direct messages, call each other, and share files.
- Plan with tasks, projects and the calendar.
- Give a Space a picture, and roles any color.

### Your account
- Stay signed in to several accounts and switch between them.
- Sign in with Google where the server offers it.
- See which app each session runs in, and hear of a new sign-in at once.`,
  },
];

const useSeen = create<{ version?: string }>()(persist((): { version?: string } => ({}), { name: "version-seen", storage: keptOnPhone("phone") }));

/** Tells once after an update that there is something to read. A new installation has nothing to compare with. */
export function tellWhatsNew(open: () => void) {
  const { version } = useSeen.getState();
  if (version === expo.version) return;
  useSeen.setState({ version: expo.version });
  if (version && releases.some((release) => release.version === expo.version)) say({ id: "whats-new", message: `Misty was updated to ${expo.version}`, action: { label: "What’s new", onPress: open } });
}
