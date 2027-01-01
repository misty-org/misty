import { useMemo, useState } from "react";
import { ExternalLink } from "lucide-react";
import {
  Badge,
  Button,
  DiffView,
  Disclosure,
  FieldError,
  PaneLoading,
  Surface,
  Text,
  diffFilesFromPatch,
  notify,
} from "@misty-ui/desktop";
import {
  changeSize,
  commandLockWarning,
  discardBotChange,
  pushBotChange,
  readBotChange,
  testResultOf,
  type BotChangeWithPatch,
} from "@misty/agent-kit/bots/botChange";
import type { BotJobChange, BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import { errorText } from "@shared/lib/format";
import { openExternalLink } from "@shared/platform/openExternalLink";

/** What a Bot changed in its own copy of a project. Nothing leaves that copy until the owner says so. */
export function BotChangeCard({
  job,
  change: reported,
}: {
  job: BotJobRecord;
  change: BotJobChange;
}) {
  const [read, setRead] = useState<BotChangeWithPatch | null>(null);
  const change = read ?? reported;
  const [reading, setReading] = useState(false);
  const [busy, setBusy] = useState(false);
  const [gone, setGone] = useState(false);
  const [pushed, setPushed] = useState<{ pr_url: string } | null>(null);
  const [error, setError] = useState("");
  const files = useMemo(() => (read ? diffFilesFromPatch(read.patch) : []), [read]);
  const tests = testResultOf(job);
  const warning = commandLockWarning(job);
  const isPushed = change.pushed || reported.pushed || Boolean(pushed);
  const pullRequest = pushed?.pr_url || change.pr_url || reported.pr_url;

  const run = async (work: () => Promise<void>) => {
    setBusy(true);
    setError("");
    try {
      await work();
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setBusy(false);
    }
  };
  const look = () => {
    if (read || reading) return;
    setReading(true);
    setError("");
    void readBotChange(job.device_id, job.id)
      .then(setRead)
      .catch((reason: unknown) => setError(errorText(reason)))
      .finally(() => setReading(false));
  };
  const push = (draft: boolean) =>
    run(async () => {
      const result = await pushBotChange(
        job.device_id,
        job.id,
        change,
        draft ? { title: job.title || change.branch, body: job.report?.done ?? "" } : undefined,
      ).catch(async (reason: unknown) => {
        // What is there now is what the owner decides about next.
        await readBotChange(job.device_id, job.id).then(setRead, () => undefined);
        throw reason;
      });
      setPushed({ pr_url: result.pr_url });
      notify({
        message: draft ? "Opened a draft pull request" : `Pushed ${result.branch}`,
        ...(result.pr_url
          ? {
              action: { label: "Open", onSelect: () => void openExternalLink(result.pr_url) },
            }
          : {}),
      });
    });
  const discard = () =>
    run(async () => {
      await discardBotChange(job.device_id, job.id);
      setGone(true);
    });

  if (gone)
    return (
      <Text size="meta" tone="muted">
        {`Discarded the change to ${change.project}.`}
      </Text>
    );
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="xl"
      data-testid={`bot-change-${job.id}`}
      className="flex flex-col gap-3 p-4"
    >
      <div className="flex items-center justify-between gap-3">
        <div className="flex min-w-0 flex-col">
          <Text size="control" weight="semibold" tone="bright">
            {change.project}
          </Text>
          <Text size="meta" tone="muted">
            {`${changeSize(change)} on ${change.branch}`}
          </Text>
        </div>
        <Badge tone={tests.tone} variant={tests.tone ? undefined : "outline"}>
          {tests.label}
        </Badge>
      </div>

      {warning ? (
        <Text size="meta" tone="waiting" wrap>
          {warning}
        </Text>
      ) : null}

      <Disclosure title="Changes" kind="row" onOpenChange={(open) => open && look()}>
        {reading ? (
          <PaneLoading label="Reading the change" />
        ) : read ? (
          <div className="flex flex-col gap-2">
            {files.map((file) => (
              <DiffView key={file.path} input={{ patch: read.patch, path: file.path }} />
            ))}
            {read.patch_cut ? (
              <Text size="meta" tone="muted" wrap>
                The change is too big to show whole. Push the branch to read all of it.
              </Text>
            ) : null}
          </div>
        ) : (
          <div className="flex flex-col gap-1">
            {change.files.map((file) => (
              <div key={file.path} className="flex items-center justify-between gap-3">
                <Text size="meta" className="min-w-0 flex-1">
                  {file.path}
                </Text>
                <Text size="meta" tone="muted">
                  {`+${file.additions} −${file.deletions}`}
                </Text>
              </div>
            ))}
          </div>
        )}
      </Disclosure>

      <FieldError message={error} />

      <div className="flex items-center justify-between gap-2">
        {isPushed ? (
          <Text size="meta" tone="muted">
            {pullRequest ? "Draft pull request open" : "Branch pushed"}
          </Text>
        ) : (
          <Button size="sm" variant="quiet" disabled={busy} onClick={() => void discard()}>
            Discard
          </Button>
        )}
        <div className="flex shrink-0 items-center gap-2">
          {isPushed ? null : (
            <Button size="sm" disabled={busy} onClick={() => void push(false)}>
              Push branch
            </Button>
          )}
          {pullRequest ? (
            <Button
              size="sm"
              icon={ExternalLink}
              onClick={() => void openExternalLink(pullRequest)}
            >
              Open pull request
            </Button>
          ) : (
            <Button size="sm" variant="primary" disabled={busy} onClick={() => void push(true)}>
              Open draft pull request
            </Button>
          )}
        </div>
      </div>
    </Surface>
  );
}
