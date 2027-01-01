import {
  changeSize,
  commandLockWarning,
  discardBotChange,
  pushBotChange,
  testResultOf,
} from "@misty/agent-kit/bots/botChange";
import type { BotJobChange, BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import { Badge, Button, ChangeCount, ConfirmSheet, GroupRow, Notice, Text } from "@misty-ui/mobile";
import { ExternalLink, FileDiff, GitBranch } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { requirePresenceStepUp } from "@/state/presenceLock";
import { openWebLink } from "@/state/webLink";
import { say } from "@/features/settings/notices/passing";
import type { PagesNavigation } from "@/app/shell/pages";
import { readBotChangeAgain, seenBotChange } from "./botChangeReads";
import { Left } from "./parts";

const few = 5;

/** What a Bot changed in its own copy of a project. Nothing leaves that copy until the person says so, and merging is left to people. */
export function ChangeCard({
  job,
  change: reported,
  navigation,
}: {
  job: BotJobRecord;
  change: BotJobChange;
  navigation: PagesNavigation;
}) {
  const { doing, problem, run } = useDoing();
  const [all, setAll] = useState(false);
  const [gone, setGone] = useState(false);
  const [asking, setAsking] = useState(false);
  const [pushed, setPushed] = useState<{ pr_url: string }>();
  const [now, setNow] = useState<BotJobChange>();
  const change = now ?? reported;
  if (gone)
    return (
      <Text
        size="meta"
        tone="muted"
        className="px-4"
      >{`Discarded the change to ${change.project}.`}</Text>
    );
  const tests = testResultOf(job);
  const warning = commandLockWarning(job);
  const isPushed = change.pushed || reported.pushed || Boolean(pushed);
  const pull = pushed?.pr_url || change.pr_url || reported.pr_url;
  const push = (draft: boolean) =>
    void run(draft ? "pull" : "push", async () => {
      await requirePresenceStepUp(
        draft ? `Open a draft pull request for ${change.branch}` : `Push ${change.branch}`,
      );
      const { branch, pr_url } = await pushBotChange(
        job.device_id,
        job.id,
        seenBotChange(job.id) ?? change,
        draft ? { title: job.title || change.branch, body: job.report?.done ?? "" } : undefined,
      ).catch(async (reason: unknown) => {
        // What is there now is what the person decides about next.
        await readBotChangeAgain(job.device_id, job.id).then(setNow, () => undefined);
        throw reason;
      });
      setPushed({ pr_url });
      say({
        id: `change:${job.id}`,
        message: draft ? "Opened a draft pull request" : `Pushed ${branch}`,
        action: pr_url ? { label: "Open", onPress: () => void openWebLink(pr_url) } : undefined,
      });
    });
  const files = all ? change.files : change.files.slice(0, few);
  return (
    <Left
      icon={GitBranch}
      title={change.project}
      line={`${changeSize(change)} on ${change.branch}`}
      end={<Badge label={tests.label} tone={tests.tone} />}
      actions={
        <>
          {isPushed ? null : (
            <Button
              variant="quiet"
              label="Discard"
              disabled={Boolean(doing)}
              onPress={() => setAsking(true)}
            />
          )}
          {isPushed ? null : (
            <Button
              label="Push branch"
              busy={doing === "push"}
              disabled={Boolean(doing)}
              onPress={() => push(false)}
            />
          )}
          {pull ? (
            <Button
              icon={ExternalLink}
              label="Open pull request"
              onPress={() => void run("open", async () => openWebLink(pull))}
            />
          ) : (
            <Button
              variant="primary"
              label="Open draft pull request"
              busy={doing === "pull"}
              disabled={Boolean(doing)}
              onPress={() => push(true)}
            />
          )}
        </>
      }
    >
      {warning ? (
        <Text size="meta" tone="waiting">
          {warning}
        </Text>
      ) : null}
      <View className="-mx-2.5">
        {files.map((file) => (
          <GroupRow
            key={file.path}
            icon={FileDiff}
            label={file.path.split("/").at(-1) ?? file.path}
            line={
              file.path.includes("/") ? file.path.slice(0, file.path.lastIndexOf("/")) : undefined
            }
            lines={1}
            end={<ChangeCount added={file.additions} removed={file.deletions} />}
            spoken={`${file.status}, ${file.additions} added, ${file.deletions} removed`}
            onPress={() =>
              navigation.navigate("BotJobFile", { botId: job.bot_id, id: job.id, path: file.path })
            }
          />
        ))}
      </View>
      {change.files.length > few ? (
        <Button
          size="sm"
          variant="quiet"
          label={all ? "Show fewer" : `Show all ${change.files.length} files`}
          className="self-start"
          onPress={() => setAll(!all)}
        />
      ) : null}
      {change.files_total > change.files.length ? (
        <Text
          size="meta"
          tone="muted"
        >{`${change.files_total - change.files.length} more files aren’t listed here.`}</Text>
      ) : null}
      {isPushed ? (
        <Text size="meta" tone="muted">
          {pull ? "Draft pull request open" : "Branch pushed"}
        </Text>
      ) : null}
      {problem ? <Notice tone="error" message={problem} /> : null}
      <ConfirmSheet
        danger
        open={asking}
        onClose={() => setAsking(false)}
        title={`Discard the change to ${change.project}?`}
        body="The Bot’s own copy of the project is deleted with the change in it. This can’t be undone."
        confirm="Discard"
        onConfirm={async () => {
          await discardBotChange(job.device_id, job.id);
          setGone(true);
        }}
      />
    </Left>
  );
}
