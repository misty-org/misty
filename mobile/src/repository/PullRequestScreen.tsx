import { forgeKindFromUrl, forgeLabelName, forgeLabelTone, prStateLabel, prStateTone, pullRequestMoves, relativeTime, reviewBadge } from "@misty/work/git/forge_words";
import type { ForgePullRequest } from "@misty/work/git/repository_types";
import { getCheckStatusLabel, checkList, pullRequestActionTitles, type PullRequestAction } from "@misty/ui/review";
import {
  ActionSheet,
  afterSheet,
  Badge,
  Button,
  ButtonPair,
  ChangeCount,
  ChangedFileRow,
  GroupRow,
  IconButton,
  KeyboardPage,
  Markdown,
  Notice,
  RowGroup,
  SectionHeading,
  Spinner,
  Text,
  TextField,
  type ItemTone,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { ArrowUp, Ellipsis, ExternalLink, GitBranch, Link2, CircleCheck, CircleDot, CircleX, CircleMinus, MessageSquare, CircleSlash } from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { Linking, RefreshControl, ScrollView, View } from "react-native";
import { askWorkspace, useAsked, useDoing } from "@/model/asked";
import type { Pages } from "@/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";
import { Byline } from "./Byline";
import { MergeSheet, MoveSheet, ReviewSheet, type ReviewKind } from "./PullRequestSheets";
import { Threads } from "./PullRequestThreads";

const copy = (text: string) => void Clipboard.setStringAsync(text);
/** The list a pull request is in once this was done to it. */
const listAfter: Partial<Record<PullRequestAction, "open" | "closed">> = { close: "closed", reopen: "open" };

export function PullRequestScreen({ route, navigation }: NativeStackScreenProps<Pages, "PullRequest">) {
  const { workspaceId, number, filter } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "pulls.get", { workspace: workspaceId, number, filter });
  // Merging or closing moves it to another list, where it is read again.
  const [last, setLast] = useState<ForgePullRequest>();
  if (asked.answer && asked.answer !== last) setLast(asked.answer);
  const [menu, setMenu] = useState(false);
  const [sheet, setSheet] = useState<ReviewKind | PullRequestAction>();
  const { problem, run } = useDoing();
  const pull = asked.answer ?? last;
  const next = (to: typeof sheet) => afterSheet(() => setSheet(to));
  const site = pull ? forgeLabelName(forgeKindFromUrl(pull.url)) : "";
  const checkOut = async () => {
    if (await run("checkout", () => askWorkspace(workspaceId, "pulls.checkout", { number }))) navigation.navigate("Changes", { workspaceId });
  };
  const moved = (list: typeof filter) => {
    if (filter !== "all") navigation.setParams({ filter: list });
  };
  return (
    <>
      <AskedPage
        title={`#${number}`}
        line={where}
        onBack={navigation.goBack}
        label="Reading the pull request"
        computer={computer}
        asked={{ ...asked, answer: pull }}
        problem={problem}
        actions={<IconButton label="More" icon={Ellipsis} onPress={() => setMenu(true)} />}
      >
        {(item) => (
          <PullRequest
            pull={item}
            workspaceId={workspaceId}
            onRefresh={asked.reload}
            onReview={() => setSheet("choose")}
            onMerge={() => setSheet("merge")}
            onFile={(path) => navigation.navigate("Diff", { workspaceId, path, source: { kind: "pull", number } })}
          />
        )}
      </AskedPage>
      {pull ? (
        <>
          <ActionSheet
            open={menu}
            onClose={() => setMenu(false)}
            label={`Pull request ${number}`}
            rows={[
              { label: `Check out ${pull.headRef}`, icon: GitBranch, onPress: () => void checkOut() },
              ...(pull.url
                ? [
                    { label: "Copy link", icon: Link2, onPress: () => copy(pull.url) },
                    { label: `Open on ${site}`, icon: ExternalLink, onPress: () => void Linking.openURL(pull.url) },
                  ]
                : []),
              ...pullRequestMoves(pull).map((move) => ({ label: pullRequestActionTitles[move], icon: move === "close" ? CircleSlash : CircleDot, danger: move === "close", onPress: () => next(move) })),
            ]}
          />
          <ActionSheet
            open={sheet === "choose"}
            onClose={() => setSheet(undefined)}
            label="Review"
            rows={[
              { label: "Approve", icon: CircleCheck, onPress: () => next("approve") },
              { label: "Request changes", icon: CircleX, onPress: () => next("request-changes") },
              { label: "Comment on the whole", icon: MessageSquare, onPress: () => next("comment") },
            ]}
          />
          <ReviewSheet kind={sheet} pull={pull} workspaceId={workspaceId} onClose={() => setSheet(undefined)} />
          <MergeSheet key={sheet === "merge" ? "merge" : "none"} open={sheet === "merge"} pull={pull} workspaceId={workspaceId} onClose={() => setSheet(undefined)} onMerged={() => moved("merged")} />
          <MoveSheet
            move={sheet}
            pull={pull}
            workspaceId={workspaceId}
            onClose={() => setSheet(undefined)}
            onMoved={(move) => {
              const list = listAfter[move];
              if (list) moved(list);
            }}
          />
        </>
      ) : null}
    </>
  );
}

const checkMarks = { green: { icon: CircleCheck, color: "tone-green" }, red: { icon: CircleX, color: "tone-red" }, amber: { icon: CircleDot, color: "tone-amber" } } as const;
/** How many files are listed before the rest have to be asked for. */
const filesAtFirst = 30;

function PullRequest({
  pull,
  workspaceId,
  onRefresh,
  onReview,
  onMerge,
  onFile,
}: {
  pull: ForgePullRequest;
  workspaceId: string;
  onRefresh: () => Promise<unknown>;
  onReview: () => void;
  onMerge: () => void;
  onFile: (path: string) => void;
}) {
  const [refreshing, setRefreshing] = useState(false);
  const open = pull.state.toLowerCase() === "open";
  const review = reviewBadge(pull.reviewDecision);
  const added = pull.additions ?? 0;
  const removed = pull.deletions ?? 0;
  return (
    <KeyboardPage foot={<CommentBox workspaceId={workspaceId} number={pull.number} />}>
      <ScrollView
        className="flex-1"
        contentContainerClassName="gap-5 py-4"
        keyboardDismissMode="interactive"
        keyboardShouldPersistTaps="handled"
        refreshControl={
          <RefreshControl
            refreshing={refreshing}
            onRefresh={() => {
              setRefreshing(true);
              void onRefresh().finally(() => setRefreshing(false));
            }}
          />
        }
      >
        <View className="gap-3 px-4">
          <Text selectable size="page" tone="bright" weight="semibold">{pull.title}</Text>
          <Byline author={pull.author} words={pull.createdAt ? `opened ${relativeTime(pull.createdAt)}` : undefined} />
          <View className="flex-row flex-wrap items-center gap-1.5">
            <Badge label={prStateLabel(pull)} tone={prStateTone(pull)} />
            {review ? <Badge {...review} /> : null}
            {pull.autoMerge ? <Badge label="Auto-merge on" tone="blue" /> : null}
            {pull.labels?.map((label) => {
              const color = pull.labelColors?.[label]?.replace("#", "");
              return <Badge key={label} label={label} tone={color ? undefined : forgeLabelTone(label)} mark={color ? <View className="size-2 rounded-full" style={{ backgroundColor: `#${color}` }} /> : undefined} />;
            })}
          </View>
          <View className="flex-row flex-wrap items-center gap-2">
            <Badge label={`${pull.headRef} → ${pull.baseRef}`} tone="blue" />
            {added || removed ? <ChangeCount added={added} removed={removed} /> : null}
          </View>
          {open ? (
            <ButtonPair>
              <Button size="lg" label="Review" onPress={onReview} />
              <Button size="lg" variant="primary" label="Merge" disabled={pull.isDraft} onPress={onMerge} />
            </ButtonPair>
          ) : null}
        </View>
        <View className="px-4">
          {pull.body?.trim() ? <Markdown text={pull.body} onCopy={copy} /> : <Text tone="muted">No description provided.</Text>}
        </View>
        {pull.checks?.length ? <Checks checks={pull.checks} /> : null}
        <Files workspaceId={workspaceId} number={pull.number} onFile={onFile} />
        {pull.headSha ? <Threads pull={{ number: pull.number, url: pull.url, headSha: pull.headSha }} workspaceId={workspaceId} /> : null}
        <Section title="Activity" count={pull.reviewComments?.length}>
          {pull.reviewComments?.length ? (
            pull.reviewComments.map((comment) => (
              <View key={comment.id} className="gap-1.5 px-4 py-2">
                <Byline author={comment.author} words={relativeTime(comment.createdAt)} />
                <Markdown text={comment.body} onCopy={copy} />
              </View>
            ))
          ) : (
            <Text tone="muted" className="px-4">No comments or reviews yet.</Text>
          )}
        </Section>
      </ScrollView>
    </KeyboardPage>
  );
}

const Section = ({ title, count, children }: { title: string; count?: number; children: ReactNode }) => (
  <View className="gap-1">
    <SectionHeading title={title} count={count || undefined} />
    {children}
  </View>
);

function Checks({ checks }: { checks: NonNullable<ForgePullRequest["checks"]> }) {
  const { label, rows } = checkList(checks);
  const toneOf = (check: (typeof rows)[number]["item"]): ItemTone | undefined => checkList([{ name: check.name, status: check.conclusion ?? check.status }]).tone;
  return (
    <Section title={`Checks · ${label}`}>
      <RowGroup>
        {rows.map(({ key, item }) => {
          const tone = toneOf(item);
          const mark = tone && tone in checkMarks ? checkMarks[tone as keyof typeof checkMarks] : undefined;
          return <GroupRow key={key} label={item.name} icon={mark?.icon ?? CircleMinus} iconColor={mark?.color} value={getCheckStatusLabel(item)} acts onPress={item.url ? () => void Linking.openURL(item.url ?? "") : undefined} />;
        })}
      </RowGroup>
    </Section>
  );
}

function Files({ workspaceId, number, onFile }: { workspaceId: string; number: number; onFile: (path: string) => void }) {
  const { computer } = useWorkspace(workspaceId);
  const { answer, problem, reload } = useAsked(computer?.id, "git.diff", { workspace: workspaceId, source: { kind: "pull", number } });
  const [all, setAll] = useState(false);
  const files = answer?.files ?? [];
  const shown = all ? files : files.slice(0, filesAtFirst);
  return (
    <Section title="Files" count={files.length}>
      {!answer ? (
        problem ? <Notice tone="error" message={problem} action={{ label: "Try again", onPress: () => void reload() }} className="mx-3" /> : <View className="px-4 py-2"><Spinner label="Reading the files" /></View>
      ) : files.length ? (
        shown.map((file) => <ChangedFileRow key={file.path} {...file} onPress={() => onFile(file.path)} />)
      ) : (
        <Text tone="muted" className="px-4">No files changed.</Text>
      )}
      {shown.length < files.length ? <Button variant="quiet" label={`Show ${files.length - shown.length} more`} className="self-center" onPress={() => setAll(true)} /> : null}
    </Section>
  );
}

function CommentBox({ workspaceId, number }: { workspaceId: string; number: number }) {
  const [text, setText] = useState("");
  const { doing, problem, run } = useDoing();
  const send = () =>
    void run("comment", async () => {
      await askWorkspace(workspaceId, "pulls.comment", { number, body: text.trim() });
      setText("");
    });
  return (
    <View className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5">
      {problem ? <Notice tone="error" message={problem} /> : null}
      <View className="flex-row items-end gap-2">
        <TextField multiline label="Leave a comment" value={text} onChangeText={setText} editable={!doing} className="max-h-32 flex-1" />
        <View className="min-h-10 justify-center">
          {doing ? <View className="size-8 items-center justify-center"><Spinner label="Posting" /></View> : <IconButton label="Post comment" icon={ArrowUp} variant={text.trim() ? "primary" : "secondary"} disabled={!text.trim()} onPress={send} />}
        </View>
      </View>
    </View>
  );
}
