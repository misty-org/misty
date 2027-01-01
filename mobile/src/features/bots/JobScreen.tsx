import type { BotJobRecord } from "@misty/agent-kit/bots/botJobTypes";
import type { SignedBotRecord } from "@misty/agent-kit/bots/botCardTypes";
import { recordedFactsOf } from "@misty/agent-kit/bots/botChange";
import { detectProofMismatch, factBadge, UNCHECKED_LINE } from "@misty/agent-kit/bots/botJobWords";
import {
  Badge,
  Button,
  EmptyState,
  GroupRow,
  Markdown,
  Notice,
  PageHeader,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Circle, CircleCheck, ExternalLink, FileText } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { PageSheet } from "@/features/calendar/PageSheet";
import { useDoing } from "@/state/asked";
import { useBots, useBotSync } from "@/state/botStore";
import { openWebLink } from "@/state/webLink";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { ChangeCard } from "./ChangeCard";
import { JobActions, jobSpent, jobStates } from "./JobCard";
import { useDeviceName } from "./names";
import { useOpenQuestions } from "./openQuestions";
import { Quiet } from "./parts";
import { QuestionBlock } from "./QuestionBlock";
import { SuggestedReplyCard } from "./SuggestedReplyCard";

/** One job of a Bot: what it planned, what it did, and what Misty itself recorded about it. */
export function JobScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotJob">) {
  const { botId, id } = route.params;
  useBotSync(botId);
  const bot = useBots((state) => state.bots.find((item) => item.id === botId));
  const job = useBots((state) => state.jobsByBot[botId]?.find((item) => item.id === id));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={job?.title || "Job"} line={bot?.name} onBack={navigation.goBack} />
      {bot && job ? (
        <Opened bot={bot} job={job} navigation={navigation} />
      ) : (
        <EmptyState title="This job is no longer listed" />
      )}
    </View>
  );
}

function Opened({
  bot,
  job,
  navigation,
}: {
  bot: SignedBotRecord;
  job: BotJobRecord;
  navigation: PagesNavigation;
}) {
  const { bottom } = useSafeAreaInsets();
  const nameOf = useDeviceName();
  const asked = useBots((state) => state.questions);
  const questions = useOpenQuestions(asked.filter((question) => question.job_id === job.id));
  const [pageId, setPageId] = useState<string>();
  const [reading, setReading] = useState(false);
  const { problem, run } = useDoing();
  const { report } = job;
  const facts = recordedFactsOf(job);
  const mismatch = detectProofMismatch(job);
  const { label, tone } = jobStates[job.state];

  return (
    <>
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-2"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
      >
        <View className="gap-2 px-4">
          <View className="flex-row flex-wrap items-center gap-2">
            <Badge label={label} tone={tone} />
            {job.taint_private ? <Badge label="Read private data" tone="amber" /> : null}
            {job.taint_outside ? <Badge label="Read outside content" tone="amber" /> : null}
          </View>
          <Text
            size="meta"
            tone="muted"
          >{`On ${nameOf(job.device_id)}, ${new Date(job.created_at).toLocaleString()}`}</Text>
          {job.stop_reason ? (
            <Text size="meta" tone="muted">
              {job.stop_reason.replace(/_/g, " ")}
            </Text>
          ) : null}
        </View>
        {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
        {questions.length ? (
          <View className="gap-3">
            {questions.map((question) => (
              <QuestionBlock key={question.id} question={question} />
            ))}
          </View>
        ) : null}
        <JobActions job={job} />
        {mismatch ? (
          <View accessibilityRole="alert" className="mx-3 gap-1 rounded-xl bg-row-hover p-3.5">
            <Text weight="semibold" tone="waiting">
              Proof mismatch
            </Text>
            <Text size="meta" tone="waiting">
              {mismatch}
            </Text>
          </View>
        ) : null}
        {job.plan.length ? (
          <View className="gap-1">
            <SectionHeading title="Plan" />
            <View className="gap-1.5 px-4">
              {job.plan.map((step, index) => (
                <Text key={index}>{`${index + 1}. ${step}`}</Text>
              ))}
            </View>
          </View>
        ) : null}
        {job.done_when.length ? (
          <View className="gap-1">
            <SectionHeading title="Done when" />
            <RowGroup>
              {job.done_when.map((item) => (
                <GroupRow
                  key={item.id || item.label}
                  icon={item.done ? CircleCheck : Circle}
                  label={item.label}
                  line={item.not_proven ?? item.skipped ?? item.evidence}
                  lines={3}
                  value={
                    item.done
                      ? "Done"
                      : item.not_proven
                        ? "Not proven"
                        : item.skipped
                          ? "Skipped"
                          : "Not yet"
                  }
                  tone={item.done ? "done" : "muted"}
                />
              ))}
            </RowGroup>
          </View>
        ) : null}
        {report ? (
          <View className="gap-1">
            <SectionHeading title="Done" />
            <View className="px-4">
              <Markdown text={report.done || "The report says nothing about what was done."} />
            </View>
          </View>
        ) : null}
        {report?.not_proven?.length ? (
          <View className="gap-1">
            <SectionHeading title="Not proven" />
            <RowGroup>
              {report.not_proven.map((item, index) => (
                <GroupRow key={index} label={item.claim} line={item.why} lines={4} />
              ))}
            </RowGroup>
          </View>
        ) : null}
        {report?.proof_unchecked ? (
          <Text size="meta" tone="muted" className="px-4">
            {UNCHECKED_LINE}
          </Text>
        ) : null}
        <View className="gap-1">
          <SectionHeading title="Proof" />
          {facts.length ? (
            <RowGroup note="Misty recorded these itself while the job ran.">
              {facts.map((fact, index) => {
                const badge = factBadge(fact);
                return (
                  <GroupRow
                    key={`${fact.at} ${index}`}
                    label={fact.summary}
                    lines={3}
                    end={<Badge label={badge.label} tone={badge.tone} />}
                  />
                );
              })}
            </RowGroup>
          ) : (
            <Quiet>No recorded checks.</Quiet>
          )}
        </View>
        {report?.change ? (
          <View className="gap-1">
            <SectionHeading title="Change" />
            <ChangeCard job={job} change={report.change} navigation={navigation} />
          </View>
        ) : null}
        {report?.skipped.length ? (
          <View className="gap-1">
            <SectionHeading title="Skipped" />
            <RowGroup>
              {report.skipped.map((item, index) => (
                <GroupRow key={index} label={item.step} line={item.reason} lines={4} />
              ))}
            </RowGroup>
          </View>
        ) : null}
        {report?.needs_you.length ? (
          <View className="gap-1">
            <SectionHeading title="Needs you" />
            <RowGroup>
              {report.needs_you.map((item, index) => {
                const { url } = item;
                return (
                  <GroupRow
                    key={index}
                    label={item.label}
                    lines={4}
                    end={
                      url ? (
                        <Button
                          size="sm"
                          icon={ExternalLink}
                          label="Open"
                          onPress={() => void run("open", async () => openWebLink(url))}
                        />
                      ) : undefined
                    }
                  />
                );
              })}
            </RowGroup>
            <Button
              label="Answer in the chat"
              className="mx-3 mt-1 self-end"
              onPress={() =>
                navigation.navigate("Conversation", { id: job.session_id || bot.thread_id })
              }
            />
          </View>
        ) : null}
        {report?.attached_page_ids?.length ? (
          <View className="gap-1">
            <SectionHeading title="Private pages" />
            <RowGroup note="Only you can see these until you add one to a Space's Library.">
              {report.attached_page_ids.map((id, index, all) => (
                <GroupRow
                  key={id}
                  icon={FileText}
                  label={all.length > 1 ? `Page ${index + 1}` : "Page"}
                  acts
                  onPress={() => {
                    setPageId(id);
                    setReading(true);
                  }}
                />
              ))}
            </RowGroup>
          </View>
        ) : null}
        {report?.suggested_replies?.length ? (
          <View className="gap-2">
            <SectionHeading title="Suggested Space replies" />
            {report.suggested_replies.map((reply) => (
              <SuggestedReplyCard key={reply.id} reply={reply} />
            ))}
          </View>
        ) : null}
        <Text size="meta" tone="muted" className="px-4">
          {jobSpent(
            report?.working_seconds ?? job.working_seconds,
            report?.cost_cents ?? job.cost_cents,
          )}
        </Text>
      </ScrollView>
      <PageSheet open={reading} pageId={pageId} onClose={() => setReading(false)} />
    </>
  );
}
