import type { Presence } from "@misty-ui/mobile";
import { useAccount } from "./accountStore";
import type { Status } from "./accountTypes";
import type { Person } from "./chatTypes";
import { onLiveMessage, onLiveOpen } from "./live";
import { server } from "./server";

/** How the server tells how someone is. */
type PersonStatus = {
  user_id: string;
  status: Exclude<Presence, "working">;
  custom_text?: string;
  custom_emoji?: string;
  custom_expires_at?: string | null;
};
type MyStatus = {
  chosen: Status["showing"];
  custom_text?: string;
  custom_emoji?: string;
  custom_expires_at?: string | null;
};

const known = new Map<string, PersonStatus>();
const listeners = new Set<() => void>();
const changed = () => listeners.forEach((listener) => listener());
export const onPeopleStatus = (listener: () => void) => {
  listeners.add(listener);
  return () => void listeners.delete(listener);
};

const LONGEST_TIMER = 2 ** 31 - 1;
let clearing: ReturnType<typeof setTimeout> | undefined;

/** A status text can end by itself. Whoever shows it hears of the next one that does. */
function watchForEnds() {
  clearTimeout(clearing);
  const ends = [...known.values()]
    .map((status) => Date.parse(status.custom_expires_at ?? ""))
    .filter((at) => at > Date.now());
  if (!ends.length) return;
  clearing = setTimeout(
    () => {
      changed();
      watchForEnds();
    },
    Math.min(LONGEST_TIMER, Math.min(...ends) - Date.now() + 50),
  );
}

/** How someone is right now, with the words they set. */
export function statusOf(id: string): Pick<Person, "presence" | "line" | "emoji"> {
  const status = known.get(id);
  if (!status) return { presence: "offline", line: undefined, emoji: undefined };
  const over =
    Boolean(status.custom_expires_at) && Date.parse(status.custom_expires_at!) <= Date.now();
  return {
    presence: status.status,
    line: (!over && status.custom_text) || undefined,
    emoji: (!over && status.custom_emoji) || undefined,
  };
}

async function load() {
  const { statuses } = await server<{ statuses: PersonStatus[] }>("/statuses");
  known.clear();
  for (const status of statuses) known.set(status.user_id, status);
  watchForEnds();
  changed();
}

onLiveOpen(() => void load().catch(() => undefined));
onLiveMessage((message) => {
  if (message.type === "status") {
    const status = message.status as PersonStatus | undefined;
    if (!status?.user_id) return;
    known.set(status.user_id, status);
    watchForEnds();
    changed();
  } else if (message.type === "status.mine") {
    const mine = message.status as MyStatus | undefined;
    if (!mine?.chosen || !useAccount.getState().account) return;
    const clearsAt = Date.parse(mine.custom_expires_at ?? "");
    useAccount.setState({
      status: {
        showing: mine.chosen,
        text: mine.custom_text ?? "",
        emoji: mine.custom_emoji || undefined,
        clearsAt: clearsAt || undefined,
      },
    });
  }
});
useAccount.subscribe((state, before) => {
  if (state.account?.id === before.account?.id) return;
  known.clear();
  clearTimeout(clearing);
  changed();
});
