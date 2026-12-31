import { useMemo, useState } from "react";
import {
  Badge,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  ListRow,
  RowGroupSection,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Switch,
  notify,
} from "@misty-ui/desktop";
import {
  pullRequestStates,
  setManyPulls,
  type ManySwitches,
  type PullRequestState,
} from "@misty/work/build/fixes";
import { useCurrentDeviceId } from "@/features/account/remoteDevices";
import { errorText } from "@/shared/lib/format";
import {
  useBuildThreads,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { chatHost, lookAtChat } from "@/desktop/shell/DesktopLayout/build-page/list/chatFacts";
import { isOpenPull, pullBadge } from "./pullWords";
import { useBuildScope, useReviewAction, useReviewRead } from "./useReview";

/** Requests to another computer are kept small. */
const AT_ONCE = 100;
type SwitchName = keyof ManySwitches;
type Outcome = { changed: string[]; refused: Record<string, string> };

function parts(ids: readonly string[]): string[][] {
  const found: string[][] = [];
  for (let at = 0; at < ids.length; at += AT_ONCE) found.push(ids.slice(at, at + AT_ONCE));
  return found;
}

/** Turns auto-fix or auto-merge on or off for several chats at once. Each change counts right away. */
export function BulkPullRequestDialog({
  threadIds,
  onClose,
}: {
  threadIds: string[];
  onClose(): void;
}) {
  const threads = useBuildThreads(useBuildScope());
  const deviceId = useCurrentDeviceId();
  const picked = useMemo(() => {
    const wanted = new Set(threadIds);
    return threads.filter((thread) => wanted.has(thread.id));
  }, [threadIds, threads]);
  const hosts = new Map<string, string | null | undefined>(
    picked.map((thread) => [thread.id, chatHost(thread, deviceId)]),
  );
  /** The chats of each computer that can be reached. */
  const byHost = (ids: readonly string[]) => {
    const groups = new Map<string | null, string[]>();
    for (const id of ids) {
      const host = hosts.get(id);
      if (host === undefined) continue;
      groups.set(host, [...(groups.get(host) ?? []), id]);
    }
    return [...groups];
  };
  const [refused, setRefused] = useState<Record<string, string>>({});
  const { busy, run } = useReviewAction();
  const { data, refresh } = useReviewRead<Record<string, PullRequestState>>(
    "fixes",
    `many ${picked.map(({ id }) => `${id}@${hosts.get(id)}`).join(" ")}`,
    async () => {
      const answers = await Promise.allSettled(
        byHost(picked.map(({ id }) => id)).map(([host, ids]) => pullRequestStates(ids, host)),
      );
      return Object.assign(
        {},
        ...answers.map((answer) => (answer.status === "fulfilled" ? answer.value : {})),
      ) as Record<string, PullRequestState>;
    },
    { host: null },
  );

  const change = async (ids: readonly string[], switches: ManySwitches): Promise<Outcome> => {
    const all: Outcome = { changed: [], refused: {} };
    for (const [host, some] of byHost(ids)) {
      for (const part of parts(some)) {
        try {
          const done = await setManyPulls(part, switches, host);
          all.changed.push(...done.changed);
          Object.assign(all.refused, done.refused);
        } catch (error) {
          // The chats on the other computers still change when one doesn’t answer.
          for (const id of part) all.refused[id] = errorText(error);
        }
      }
      for (const id of some) void lookAtChat(id, host);
    }
    await refresh();
    return all;
  };

  const flip = (name: SwitchName, on: boolean) =>
    void run(async () => {
      const before = data ?? {};
      const ids = picked.map(({ id }) => id).filter((id) => Boolean(before[id]?.[name]) !== on);
      const done = await change(ids, { [name]: on });
      setRefused(done.refused);
      if (!done.changed.length) return;
      const what = name === "auto_fix" ? "Auto-fix" : "Auto-merge";
      const count = done.changed.length === 1 ? "1 chat" : `${done.changed.length} chats`;
      notify({
        message: `${what} is ${on ? "on" : "off"} for ${count}`,
        action: {
          label: "Undo",
          onSelect: () =>
            void change(done.changed, { [name]: !on }).then((undone) => {
              if (Object.keys(undone.refused).length)
                notify({ tone: "error", message: "Some chats couldn’t be changed back" });
            }),
        },
      });
    });

  const open = picked.filter(({ id }) => {
    const pull = data?.[id];
    return !pull || isOpenPull(pull);
  });
  const isOn = (name: SwitchName) =>
    open.length > 0 && open.every(({ id }) => Boolean(data?.[id]?.[name]));

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>
            {picked.length === 1
              ? "Pull request of 1 chat"
              : `Pull requests of ${picked.length} chats`}
          </DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            <SettingsSection>
              <SettingsRow
                label="Auto-fix"
                description="Lets Misty fix checks, comments and conflicts, and push to each pull request’s own branch"
              >
                <Switch
                  aria-label="Auto-fix for all of them"
                  checked={isOn("auto_fix")}
                  disabled={busy || !data || !open.length}
                  onCheckedChange={(on) => flip("auto_fix", on)}
                />
              </SettingsRow>
              <SettingsRow
                label="Auto-merge"
                description="Merges each one when its checks pass and nothing is left to fix"
              >
                <Switch
                  aria-label="Auto-merge for all of them"
                  checked={isOn("auto_merge")}
                  disabled={busy || !data || !open.length}
                  onCheckedChange={(on) => flip("auto_merge", on)}
                />
              </SettingsRow>
            </SettingsSection>
            <RowGroupSection title="Chats" count={picked.length}>
              {picked.map((thread) => (
                <Chat
                  key={thread.id}
                  thread={thread}
                  pull={data?.[thread.id]}
                  offline={hosts.get(thread.id) === undefined}
                  refused={refused[thread.id]}
                />
              ))}
            </RowGroupSection>
          </RowGroupStack>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}

function Chat({
  thread,
  pull,
  offline,
  refused,
}: {
  thread: BuildThread;
  pull: PullRequestState | undefined;
  offline: boolean;
  refused: string | undefined;
}) {
  const badge = pull && pullBadge(pull);
  const on = [pull?.auto_fix && "auto-fix", pull?.auto_merge && "auto-merge"].filter(Boolean);
  const line = offline
    ? "Its computer is offline, so it isn’t changed"
    : refused ||
      (pull
        ? [`#${pull.number}`, on.length ? `${on.join(" and ")} on` : "", pull.why]
            .filter(Boolean)
            .join(", ")
        : "No pull request linked yet");
  return (
    <ListRow
      label={thread.title}
      description={line}
      badge={badge ? <Badge tone={badge.tone}>{badge.label}</Badge> : undefined}
    />
  );
}
