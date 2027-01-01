import { itemRemote, readsCheckLog } from "@misty/core/git/forgeItems";
import {
  forgeKindFromUrl,
  forgeLabelName,
  prStateLabel,
  prStateTone,
  pullRequestMoves,
  relativeTime,
  reviewBadge,
} from "@misty/core/git/forgeWords";
import { sourceBranch, sourceName } from "@misty/core/workspaces/workspaceName";
import type { ForgePullRequest } from "@misty/core/git/repositoryTypes";
import {
  getCheckStatusLabel,
  checkList,
  pullRequestActionTitles,
  type PullRequestAction,
} from "@misty-ui/shared/review";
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
  type ItemTone,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import {
  Ellipsis,
  ExternalLink,
  GitBranch,
  Link2,
  CircleCheck,
  CircleDot,
  CircleX,
  CircleMinus,
  MessageSquare,
  CircleSlash,
  FolderGit2,
  NotebookPen,
  Pencil,
  Route,
  Square,
  SquareCheck,
  Tag,
  UserRoundPlus,
  Users,
  Wrench,
} from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { Linking, RefreshControl, ScrollView, View } from "react-native";
import { askAgent, AskAgentSheet } from "@/features/build/AskAgent";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import type { Pages } from "@/app/shell/pages";
import { AskedPage, useWorkspace } from "./AskedPage";
import { BatchSwitch, canBatch } from "./BatchReview";
import { Byline } from "./Byline";
import { CommentBox } from "./CommentBox";
import { isOpen, providerOf, type ForgeItem } from "./forgeItem";
import { ForgeLabels } from "./ForgeLabels";
import { ItemFieldSheet } from "./ItemFieldSheet";
import { EditItemSheet } from "./ItemSheets";
import { PrivateNotesSheet } from "./PrivateNotesSheet";
import { MergeSheet, MoveSheet, ReviewSheet, type ReviewKind } from "./PullRequestSheets";
import { ReviewersSheet } from "./ReviewersSheet";
import { Threads } from "./PullRequestThreads";
import {
  setViewed,
  useReview,
  type Review,
  type ReviewPlace,
  type ReviewedPull,
} from "./reviewStore";
import { askForCheckFix, canFixChecks } from "./sourceDraft";
import { StackSection, useStack } from "./StackSection";

const copy = (text: string) => void Clipboard.setStringAsync(text);
/** The list a pull request is in once this was done to it. */
const listAfter: Partial<Record<PullRequestAction, "open" | "closed">> = {
  close: "closed",
  reopen: "open",
};

export function PullRequestScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "PullRequest">) {
  const { workspaceId, number, filter, url } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "pulls.get", {
    workspace: workspaceId,
    number,
    filter,
    url,
  });
  // Merging or closing moves it to another list, where it is read again.
  const [last, setLast] = useState<ForgePullRequest>();
  if (asked.answer && asked.answer !== last) setLast(asked.answer);
  const [menu, setMenu] = useState(false);
  const [sheet, setSheet] = useState<
    ReviewKind | PullRequestAction | "edit" | "labels" | "assignees" | "reviewers" | "notes"
  >();
  const { problem, run } = useDoing();
  const pull = asked.answer ?? last;
  const next = (to: typeof sheet) => afterSheet(() => setSheet(to));
  const site = pull ? forgeLabelName(forgeKindFromUrl(pull.url)) : "";
  // GitLab's own revision comes from its pipelines.
  const provider = pull && providerOf(pull);
  const headSha = (provider === "GitLab" ? pull?.ciHeadSha : pull?.headSha) ?? null;
  const reviewed: ReviewedPull | undefined =
    pull && provider && headSha
      ? { number, url: pull.url, headSha, open: isOpen(pull) }
      : undefined;
  const { place, review, problem: unread, refresh } = useReview(workspaceId, reviewed);
  const stack = useStack(place?.folder, pull);
  const item: ForgeItem | undefined = pull && {
    kind: "pull",
    number,
    url: pull.url,
    headSha,
    state: pull.state,
  };
  const remote = provider && pull && itemRemote(pull.url, number);
  const changes = provider && headSha && item && isOpen(item);
  const checkOut = async () => {
    if (await run("checkout", () => askWorkspace(workspaceId, "pulls.checkout", { number })))
      navigation.navigate("Changes", { workspaceId });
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
            headSha={headSha}
            place={place}
            review={review}
            unread={unread}
            stack={stack}
            onRefresh={() => Promise.all([asked.reload(), refresh(), stack.reload()])}
            onReview={() => setSheet("choose")}
            onMerge={() => setSheet("merge")}
            onMerged={() => moved("merged")}
            onGuide={
              reviewed
                ? () => navigation.navigate("GuidedReview", { workspaceId, pull: reviewed })
                : undefined
            }
            onNotes={() => setSheet("notes")}
            onPull={(other) =>
              navigation.push("PullRequest", { workspaceId, number: other, filter: "all" })
            }
            onCheck={
              remote && headSha
                ? ({ name, url }) => {
                    if (url && readsCheckLog(remote, url))
                      navigation.navigate("Check", {
                        workspaceId,
                        number,
                        url: item.url,
                        headSha,
                        name,
                        checkUrl: url,
                        open: isOpen(item),
                      });
                    else if (url) void Linking.openURL(url);
                  }
                : undefined
            }
            onFile={(path) =>
              navigation.navigate("Diff", {
                workspaceId,
                path,
                source: { kind: "pull", number },
                pull: reviewed,
              })
            }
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
              {
                label: `Check out ${pull.headRef}`,
                icon: GitBranch,
                onPress: () => void checkOut(),
              },
              ...(pull.url
                ? [
                    { label: "Copy link", icon: Link2, onPress: () => copy(pull.url) },
                    {
                      label: `Open on ${site}`,
                      icon: ExternalLink,
                      onPress: () => void Linking.openURL(pull.url),
                    },
                  ]
                : []),
              ...(changes
                ? [
                    {
                      label: "Edit title and description",
                      icon: Pencil,
                      onPress: () => next("edit"),
                    },
                    { label: "Reviewers", icon: UserRoundPlus, onPress: () => next("reviewers") },
                    { label: "Labels", icon: Tag, onPress: () => next("labels") },
                    ...(provider === "GitHub"
                      ? [{ label: "Assignees", icon: Users, onPress: () => next("assignees") }]
                      : []),
                  ]
                : []),
              {
                label: "New worktree from it",
                icon: FolderGit2,
                onPress: () =>
                  navigation.navigate("NewWorktree", {
                    workspaceId,
                    branch: sourceBranch(sourceName({ key: `pr-${number}`, title: pull.title })),
                    base: pull.headSha ?? undefined,
                  }),
              },
              ...pullRequestMoves(pull, Boolean(stack.stack)).map((move) => ({
                label: pullRequestActionTitles[move],
                icon: move === "close" ? CircleSlash : CircleDot,
                danger: move === "close",
                onPress: () => next(move),
              })),
            ]}
          />
          <ActionSheet
            open={sheet === "choose"}
            onClose={() => setSheet(undefined)}
            label="Review"
            rows={[
              { label: "Approve", icon: CircleCheck, onPress: () => next("approve") },
              { label: "Request changes", icon: CircleX, onPress: () => next("request-changes") },
              {
                label: "Comment on the whole",
                icon: MessageSquare,
                onPress: () => next("comment"),
              },
            ]}
          />
          {item && headSha ? (
            <>
              <EditItemSheet
                open={sheet === "edit"}
                item={item}
                workspaceId={workspaceId}
                onClose={() => setSheet(undefined)}
              />
              <ItemFieldSheet
                field={sheet === "labels" || sheet === "assignees" ? sheet : undefined}
                item={item}
                workspaceId={workspaceId}
                onClose={() => setSheet(undefined)}
              />
              <ReviewersSheet
                open={sheet === "reviewers"}
                pull={pull}
                headSha={headSha}
                workspaceId={workspaceId}
                onClose={() => setSheet(undefined)}
              />
            </>
          ) : null}
          {place && review ? (
            <PrivateNotesSheet
              open={sheet === "notes"}
              place={place}
              notes={review.kept}
              onClose={() => setSheet(undefined)}
              onDraft={(prompt) => afterSheet(() => askAgent(workspaceId, prompt))}
            />
          ) : null}
          <AskAgentSheet />
          <ReviewSheet
            kind={sheet}
            pull={pull}
            workspaceId={workspaceId}
            onClose={() => setSheet(undefined)}
          />
          <MergeSheet
            key={sheet === "merge" ? "merge" : "none"}
            open={sheet === "merge"}
            pull={pull}
            workspaceId={workspaceId}
            onClose={() => setSheet(undefined)}
            onMerged={() => moved("merged")}
          />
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

const checkMarks = {
  green: { icon: CircleCheck, color: "tone-green" },
  red: { icon: CircleX, color: "tone-red" },
  amber: { icon: CircleDot, color: "tone-amber" },
} as const;
/** How many files are listed before the rest have to be asked for. */
const filesAtFirst = 30;

function PullRequest({
  pull,
  workspaceId,
  headSha,
  place,
  review: reading,
  unread,
  stack,
  onRefresh,
  onReview,
  onMerge,
  onMerged,
  onGuide,
  onNotes,
  onPull,
  onFile,
  onCheck,
}: {
  pull: ForgePullRequest;
  workspaceId: string;
  headSha: string | null;
  /** Where its review is, once the computer said where the project is. */
  place?: ReviewPlace;
  review?: Review;
  /** Why its diff can’t be read. */
  unread?: string;
  stack: ReturnType<typeof useStack>;
  onRefresh: () => Promise<unknown>;
  onReview: () => void;
  onMerge: () => void;
  onMerged: () => void;
  onGuide?: () => void;
  onNotes: () => void;
  onPull: (number: number) => void;
  onFile: (path: string) => void;
  /** Shows what a check's jobs printed. */
  onCheck?: (check: PullCheck) => void;
}) {
  const [refreshing, setRefreshing] = useState(false);
  const open = pull.state.toLowerCase() === "open";
  const review = reviewBadge(pull.reviewDecision);
  const added = pull.additions ?? 0;
  const removed = pull.deletions ?? 0;
  return (
    <KeyboardPage
      reading
      foot={
        <CommentBox
          onPost={(body) =>
            askWorkspace(workspaceId, "pulls.comment", { number: pull.number, body })
          }
        />
      }
    >
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-5 py-4"
        keyboardDismissMode={keyboardDismissMode}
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
          <Text selectable size="page" tone="bright" weight="semibold">
            {pull.title}
          </Text>
          <Byline
            author={pull.author}
            words={pull.createdAt ? `opened ${relativeTime(pull.createdAt)}` : undefined}
          />
          <View className="flex-row flex-wrap items-center gap-1.5">
            <Badge label={prStateLabel(pull)} tone={prStateTone(pull)} />
            {review ? <Badge {...review} /> : null}
            {pull.autoMerge ? <Badge label="Auto-merge on" tone="blue" /> : null}
            <ForgeLabels labels={pull.labels ?? []} colors={pull.labelColors} />
          </View>
          <View className="flex-row flex-wrap items-center gap-2">
            <Badge label={`${pull.headRef} → ${pull.baseRef}`} tone="blue" />
            {added || removed ? <ChangeCount added={added} removed={removed} /> : null}
          </View>
          {open ? (
            <ButtonPair>
              <Button size="lg" label="Review" onPress={onReview} />
              {/* One in a stack merges with the ones under it, further down. */}
              {stack.stack ? null : (
                <Button
                  size="lg"
                  variant="primary"
                  label="Merge"
                  disabled={pull.isDraft || !stack.single}
                  onPress={onMerge}
                />
              )}
            </ButtonPair>
          ) : null}
          {stack.problem ? (
            <Notice
              message={stack.problem}
              action={{ label: "Refresh stack", onPress: () => void stack.reload() }}
            />
          ) : null}
        </View>
        <View className="px-4">
          {pull.body?.trim() ? (
            <Markdown text={pull.body} onCopy={copy} />
          ) : (
            <Text tone="muted">No description provided.</Text>
          )}
        </View>
        {place && stack.stack && !stack.problem ? (
          <StackSection
            folder={place.folder}
            workspaceId={workspaceId}
            pull={pull}
            stack={stack.stack}
            onOpen={onPull}
            onMerged={onMerged}
          />
        ) : null}
        {pull.checks?.length ? (
          <Checks
            checks={pull.checks}
            onOpen={onCheck}
            onFix={
              place && canFixChecks(pull)
                ? () => askForCheckFix(workspaceId, place.folder, pull)
                : undefined
            }
          />
        ) : null}
        <Files
          workspaceId={workspaceId}
          number={pull.number}
          place={place}
          review={reading}
          unread={unread}
          reads={Boolean(onGuide)}
          onFile={onFile}
        />
        {onGuide ? (
          <RowGroup note={reading?.problem}>
            <GroupRow
              icon={Route}
              label="Guided review"
              line="Walk through the changes a stop at a time"
              onPress={onGuide}
            />
            {reading?.kept.length ? (
              <GroupRow
                icon={NotebookPen}
                label="Private notes"
                value={String(reading.kept.length)}
                acts
                onPress={onNotes}
              />
            ) : null}
          </RowGroup>
        ) : null}
        {place && reading && canBatch({ place, review: reading }) ? (
          <BatchSwitch place={place} review={reading} />
        ) : null}
        {headSha ? (
          <Threads
            pull={{ number: pull.number, url: pull.url, headSha }}
            workspaceId={workspaceId}
          />
        ) : null}
        <Section title="Activity" count={pull.reviewComments?.length}>
          {pull.reviewComments?.length ? (
            pull.reviewComments.map((comment) => (
              <View key={comment.id} className="gap-1.5 px-4 py-2">
                <Byline author={comment.author} words={relativeTime(comment.createdAt)} />
                <Markdown text={comment.body} onCopy={copy} />
              </View>
            ))
          ) : (
            <Text tone="muted" className="px-4">
              No comments or reviews yet.
            </Text>
          )}
        </Section>
      </ScrollView>
    </KeyboardPage>
  );
}

const Section = ({
  title,
  count,
  children,
}: {
  title: string;
  count?: number;
  children: ReactNode;
}) => (
  <View className="gap-1">
    <SectionHeading title={title} count={count || undefined} />
    {children}
  </View>
);

type PullCheck = NonNullable<ForgePullRequest["checks"]>[number];
function Checks({
  checks,
  onOpen,
  onFix,
}: {
  checks: PullCheck[];
  onOpen?: (check: PullCheck) => void;
  /** Asks an agent about the ones that failed. */ onFix?: () => Promise<void>;
}) {
  const { doing, problem, run } = useDoing();
  const { label, rows } = checkList(checks);
  const toneOf = (check: (typeof rows)[number]["item"]): ItemTone | undefined =>
    checkList([{ name: check.name, status: check.conclusion ?? check.status }]).tone;
  return (
    <Section title={`Checks · ${label}`}>
      <RowGroup>
        {rows.map(({ key, item }) => {
          const tone = toneOf(item);
          const mark =
            tone && tone in checkMarks ? checkMarks[tone as keyof typeof checkMarks] : undefined;
          return (
            <GroupRow
              key={key}
              label={item.name}
              icon={mark?.icon ?? CircleMinus}
              iconColor={mark?.color}
              value={getCheckStatusLabel(item)}
              onPress={
                item.url
                  ? () => (onOpen ? onOpen(item) : void Linking.openURL(item.url ?? ""))
                  : undefined
              }
            />
          );
        })}
      </RowGroup>
      {problem ? <Notice tone="error" message={problem} className="mx-3 mt-2" /> : null}
      {onFix ? (
        <Button
          icon={Wrench}
          label="Draft check fix"
          busy={Boolean(doing)}
          className="mx-3 mt-2 self-start"
          onPress={() => void run("fix", onFix)}
        />
      ) : null}
    </Section>
  );
}

function Files({
  workspaceId,
  number,
  place,
  review,
  unread,
  reads,
  onFile,
}: {
  workspaceId: string;
  number: number;
  place?: ReviewPlace;
  review?: Review;
  unread?: string;
  /** Its files come with its review. Otherwise only their names are asked for. */
  reads: boolean;
  onFile: (path: string) => void;
}) {
  const { computer } = useWorkspace(workspaceId);
  const listed = useAsked(
    computer?.id,
    "git.diff",
    !reads || (unread && !review?.diff)
      ? { workspace: workspaceId, source: { kind: "pull", number } }
      : undefined,
  );
  const [all, setAll] = useState(false);
  const { doing, problem: unmarked, run } = useDoing();
  const answer = review?.diff ?? listed.answer;
  const snapshot = review?.snapshot;
  // GitLab keeps no record of which files were looked at.
  const marks = snapshot && !snapshot.gitlab ? snapshot.files : undefined;
  const files = answer?.files ?? [];
  const shown = all ? files : files.slice(0, filesAtFirst);
  const seen = marks ? files.filter((file) => marks.get(file.path)).length : 0;
  return (
    <Section
      title={marks && files.length ? `Files · ${seen} of ${files.length} viewed` : "Files"}
      count={marks ? undefined : files.length}
    >
      {unmarked ? <Notice tone="error" message={unmarked} className="mx-3 mb-1" /> : null}
      {!answer ? (
        listed.problem ? (
          <Notice
            tone="error"
            message={listed.problem}
            action={{ label: "Try again", onPress: () => void listed.reload() }}
            className="mx-3"
          />
        ) : (
          <View className="px-4 py-2">
            <Spinner label="Reading the files" />
          </View>
        )
      ) : files.length ? (
        shown.map(({ path, added, removed }) => {
          const viewed = marks?.get(path);
          return (
            <ChangedFileRow
              key={path}
              path={path}
              added={added}
              removed={removed}
              action={
                place && viewed !== undefined
                  ? {
                      label: viewed ? "Unmark as viewed:" : "Mark as viewed:",
                      icon: viewed ? SquareCheck : Square,
                      disabled: Boolean(doing),
                      onPress: () => void run(path, () => setViewed(place, path, !viewed)),
                    }
                  : undefined
              }
              onPress={() => onFile(path)}
            />
          );
        })
      ) : (
        <Text tone="muted" className="px-4">
          No files changed.
        </Text>
      )}
      {shown.length < files.length ? (
        <Button
          variant="quiet"
          label={`Show ${files.length - shown.length} more`}
          className="self-center"
          onPress={() => setAll(true)}
        />
      ) : null}
    </Section>
  );
}
