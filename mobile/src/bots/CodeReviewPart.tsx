import { commandLockWarning, draftPrPrompt, extractBotCodeReview, isProtectedBranch, plainBranch, pushBranchPrompt, testResultOf } from "@misty/work/bots/bot_code_review";
import type { SignedBotRecord } from "@misty/work/bots/bot_card_types";
import type { BotJobRecord } from "@misty/work/bots/bot_job_types";
import { Badge, Button, ChangeCount, ConfirmSheet, GroupRow, Icon, Notice, RowGroup, SectionHeading, Text } from "@misty/ui-native";
import { ExternalLink, FileDiff, GitBranch } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import { useStore } from "@/model/store";
import { openWebLink } from "@/model/web_link";
import type { PagesNavigation } from "@/shell/pages";
import { reviewFiles } from "./code_review";
import { useDeviceName } from "./names";

/** The code a job changed, on its own branch. Merging is left to people. */
export function CodeReviewPart({ bot, job, navigation }: { bot: SignedBotRecord; job: BotJobRecord; navigation: PagesNavigation }) {
  const nameOf = useDeviceName();
  const review = useMemo(() => extractBotCodeReview(job), [job]);
  const files = useMemo(() => (review ? reviewFiles(review) : []), [review]);
  const [asking, setAsking] = useState<"push" | "pull">();
  const [sent, setSent] = useState<string>();
  const { problem, run } = useDoing();
  if (!review) return null;

  const branch = plainBranch(review.branch);
  const isProtected = isProtectedBranch(branch);
  const tests = testResultOf(job);
  const locked = commandLockWarning(job);
  const computer = nameOf(job.device_id);
  // The branch is only on the computer the job ran on, so that is the one asked.
  const ask = (text: string) => useStore.getState().send(bot.thread_id, { text, deviceId: job.device_id, bot: { provider: bot.provider, instructions: bot.instructions } });
  const { prUrl } = review;

  return (
    <View className="gap-2">
      <SectionHeading title="Code review" />
      <View className="flex-row flex-wrap items-center gap-2 px-4">
        <Icon icon={GitBranch} size="detail" />
        <Text weight="medium" className="min-w-0 shrink">{branch || "Feature branch"}</Text>
        <Badge label={tests.label} tone={tests.tone} />
      </View>
      {locked ? <Text size="meta" tone="waiting" className="px-4">{locked}</Text> : null}
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      {files.length ? (
        <RowGroup>
          {files.map((file) => (
            <GroupRow
              key={file.path}
              icon={FileDiff}
              label={file.path}
              lines={2}
              end={<ChangeCount added={file.added} removed={file.removed} />}
              spoken={`${file.added} added, ${file.removed} removed`}
              onPress={() => navigation.navigate("BotJobFile", { botId: bot.id, id: job.id, path: file.path })}
            />
          ))}
        </RowGroup>
      ) : (
        <Text size="meta" tone="muted" className="px-4">The changes weren't sent with the report.</Text>
      )}
      <Text size="meta" tone="muted" className="px-4">
        {isProtected ? "Bots never push to main or master, so this needs a branch of its own first." : "Bots push feature branches and open draft PRs only. Merging is always up to you."}
      </Text>
      {sent ? <Text size="meta" tone="muted" className="px-4">{sent}</Text> : null}
      <View className="flex-row flex-wrap justify-end gap-2 px-3">
        {prUrl ? <Button icon={ExternalLink} label="Open pull request" onPress={() => void run("open", async () => openWebLink(prUrl))} /> : null}
        <Button label="Push branch" disabled={isProtected || !job.device_id} onPress={() => setAsking("push")} />
        {prUrl ? null : <Button variant="primary" label="Open draft PR" disabled={isProtected || !job.device_id} onPress={() => setAsking("pull")} />}
      </View>
      <ConfirmSheet
        open={Boolean(asking)}
        onClose={() => setAsking(undefined)}
        title={asking === "push" ? `Push ${branch}?` : `Open a draft PR for ${branch}?`}
        body={`${bot.name} does this on ${computer}, where the branch is. If that computer is offline, it waits for it.`}
        confirm={asking === "push" ? "Push branch" : "Open draft PR"}
        onConfirm={async () => {
          await ask(asking === "push" ? pushBranchPrompt(branch) : draftPrPrompt(branch, review.prTitle ?? job.title ?? branch));
          setSent(`Sent to ${bot.name} on ${computer}. Its answer comes in the chat.`);
        }}
      />
    </View>
  );
}
