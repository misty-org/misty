import type { DiffSource } from "@misty/core/git/repositoryRequests";
import type { WorkingTreeArea } from "@misty/core/git/workingTree";
import { turnReviewFiles } from "@misty/agent-kit/turns/turnReview";
import type { DiffInput, DiffLineRef } from "@misty-ui/shared/review";
import {
  Button,
  ChangeCount,
  DiffView,
  EmptyState,
  Icon,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  Text,
  useDiffRows,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Check, ChevronLeft, ChevronRight, FileDiff, WrapText } from "lucide-react-native";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { askWorkspace, useAsked, useDoing, workspaceGone } from "@/state/asked";
import { useDiffLook } from "@/state/diffLook";
import { useStore } from "@/state/store";
import { readTurn } from "@/state/turnReading";
import type { Pages } from "@/app/shell/pages";
import { useWorkspace } from "./AskedPage";
import { BatchBar, canBatch } from "./BatchReview";
import { LineCommentSheet } from "./LineCommentSheet";
import { hangingNotes, LineNotes } from "./LineNotes";
import {
  keepNote,
  postNote,
  readNotes,
  setViewed,
  useReview,
  type Review,
  type ReviewPlace,
  type ReviewedPull,
} from "./reviewStore";

type Sides = { path: string; added?: number; removed?: number };

export function DiffScreen({ route, navigation }: NativeStackScreenProps<Pages, "Diff">) {
  const { params } = route;
  const go = (path: string) => navigation.setParams({ path });
  return (
    <View className="flex-1 bg-charcoal-bg">
      {"workspaceId" in params ? (
        params.pull ? (
          <InPull
            key={params.path}
            {...params}
            pull={params.pull}
            onBack={navigation.goBack}
            onGo={go}
          />
        ) : (
          <InRepository key={params.path} {...params} onBack={navigation.goBack} onGo={go} />
        )
      ) : (
        <InTurn key={params.path} {...params} onBack={navigation.goBack} onGo={go} />
      )}
    </View>
  );
}

type Going = { path: string; onBack: () => void; onGo: (path: string) => void };

/** The most of one file that is drawn, as when its computer sends one file at a time. */
const mostPatch = 1_000_000;

/** A file of a pull request, with what is written on its lines. */
function InPull({
  workspaceId,
  source,
  pull,
  path,
  onBack,
  onGo,
}: Going & { workspaceId: string; source: DiffSource; pull: ReviewedPull }) {
  const { place, review, problem: unread, refresh } = useReview(workspaceId, pull);
  const { doing, problem, run } = useDoing();
  // Each comment starts with an empty sheet, also a second one on the same line.
  const [writing, setWriting] = useState<{ line: DiffLineRef; id: number; open: boolean }>();
  const { diff, snapshot, notes, notesProblem } = review ?? {};
  useEffect(() => {
    if (place && snapshot && !notes && !notesProblem) void readNotes(place);
  }, [notes, notesProblem, place, snapshot]);
  const files = diff?.files ?? [];
  const file = files.find((each) => each.path === path);
  const tooLarge = (file?.patch.length ?? 0) > mostPatch;
  const inputs = useMemo(
    () =>
      file?.patch && !tooLarge
        ? [{ path, patch: file.patch, previousPath: file.previousPath ?? undefined }]
        : [],
    [file, path, tooLarge],
  );
  // A whole diff that can't be read still opens a file at a time.
  if (!diff && unread)
    return (
      <InRepository
        workspaceId={workspaceId}
        source={source}
        path={path}
        onBack={onBack}
        onGo={onGo}
      />
    );
  const viewed = snapshot?.files.get(path);
  const mark = () =>
    void run("viewed", async () => {
      if (!place || !snapshot) return;
      await setViewed(place, path, !viewed);
      if (viewed) return;
      // On to the next one that wasn't looked at.
      const at = files.findIndex((each) => each.path === path);
      const next = [...files.slice(at + 1), ...files.slice(0, at)].find(
        (each) => !snapshot.files.get(each.path),
      );
      if (next) onGo(next.path);
    });
  const writes = place && snapshot && pull.open && viewed !== undefined;
  return (
    <>
      <FileChanges
        path={path}
        file={file}
        files={files}
        inputs={inputs}
        previousPath={file?.previousPath ?? undefined}
        onBack={onBack}
        onGo={onGo}
        problem={problem}
        waiting={diff ? undefined : <PaneLoading label="Reading the changes" />}
        nothing={
          file
            ? tooLarge
              ? "Too much changed to show here"
              : "No text preview available"
            : "This file isn’t changed anymore"
        }
        over={
          place && review ? (
            <>
              {review.problem ? (
                <Notice
                  message={review.problem}
                  action={{ label: "Refresh", onPress: () => void refresh() }}
                  className="mx-3 mt-3"
                />
              ) : null}
              {notesProblem ? (
                <Notice
                  message={notesProblem}
                  action={{ label: "Try again", onPress: () => void readNotes(place) }}
                  className="mx-3 mt-3"
                />
              ) : null}
              {canBatch({ place, review }) ? <BatchBar place={place} review={review} /> : null}
            </>
          ) : undefined
        }
        written={place && review ? { place, review } : undefined}
        active={writing?.open ? writing.line : undefined}
        onLine={
          writes
            ? (line) => setWriting({ line, id: (writing?.id ?? 0) + 1, open: true })
            : undefined
        }
        action={
          snapshot && !snapshot.gitlab && viewed !== undefined ? (
            <Button
              label={viewed ? "Viewed" : "Mark viewed"}
              icon={viewed ? Check : undefined}
              accessibilityLabel={viewed ? "Unmark viewed" : "Mark viewed"}
              busy={doing === "viewed"}
              onPress={mark}
            />
          ) : undefined
        }
      />
      {writing && writes && file ? (
        <LineCommentSheet
          key={writing.id}
          open={writing.open}
          onClose={() => setWriting({ ...writing, open: false })}
          path={path}
          patch={file.patch}
          line={writing.line}
          provider={snapshot.gitlab ? "GitLab" : "GitHub"}
          batch={review?.batch}
          onPost={(draft) => postNote(place, draft)}
          onKeep={snapshot.gitlab ? undefined : (draft) => keepNote(place, draft)}
        />
      ) : null}
    </>
  );
}

function InRepository({
  workspaceId,
  source,
  path,
  onBack,
  onGo,
}: Going & { workspaceId: string; source: DiffSource }) {
  const { computer } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "git.diff", { workspace: workspaceId, source, path });
  const all = useAsked(computer?.id, "git.diff", { workspace: workspaceId, source });
  const { doing, problem, run } = useDoing();
  const file = asked.answer?.files[0];
  const files = all.answer?.files ?? [];
  const inputs = useMemo(
    () =>
      file?.patch
        ? [{ path, patch: file.patch, previousPath: file.previousPath ?? undefined }]
        : [],
    [file, path],
  );
  const area: WorkingTreeArea | undefined =
    source.kind !== "working" || source.scope === "base"
      ? undefined
      : source.scope === "staged"
        ? "staged"
        : "unstaged";
  // Once it is staged, the next file takes its place, so a review goes on.
  const stage = () =>
    void run("stage", async () => {
      const at = files.findIndex((each) => each.path === path);
      const next = files[at + 1] ?? files[at - 1];
      await askWorkspace(workspaceId, "git.stage", { paths: [path], undo: area === "staged" });
      if (next) onGo(next.path);
      else onBack();
    });
  const why =
    computer?.online === false
      ? `${computer.name} is asleep or offline. This is read from it, so it has to be awake.`
      : asked.problem;
  return (
    <FileChanges
      path={path}
      file={file}
      files={files}
      inputs={inputs}
      previousPath={file?.previousPath ?? undefined}
      onBack={onBack}
      onGo={onGo}
      problem={problem}
      waiting={
        !computer ? (
          <EmptyState title={workspaceGone} />
        ) : asked.answer ? undefined : (
          <PaneLoading
            label="Reading the changes"
            problem={why}
            onRetry={() => void asked.reload()}
          />
        )
      }
      nothing={
        file
          ? file.tooLarge
            ? "Too much changed to show here"
            : "No text preview available"
          : "This file isn’t changed anymore"
      }
      action={
        area && file ? (
          <Button
            label={area === "staged" ? "Unstage" : "Stage"}
            busy={doing === "stage"}
            onPress={stage}
          />
        ) : undefined
      }
    />
  );
}

/** What a turn did to a file as it was recorded then. It is readable while the computer sleeps. */
function InTurn({
  conversationId,
  runId,
  path,
  onBack,
  onGo,
}: Going & { conversationId: string; runId: string }) {
  const turn = useStore((state) =>
    state.conversations
      .find((item) => item.id === conversationId)
      ?.turns.find((item) => item.run.id === runId),
  );
  const files = useMemo(() => {
    if (!turn) return [];
    const { body } = readTurn(turn);
    return turnReviewFiles(body.changes, body.items);
  }, [turn]);
  const file = files.find((item) => item.path === path);
  return (
    <FileChanges
      path={path}
      file={file}
      files={files}
      inputs={file?.changes ?? []}
      onBack={onBack}
      onGo={onGo}
      nothing="The lines of this change weren’t kept"
    />
  );
}

function FileChanges({
  path,
  file,
  files,
  inputs,
  previousPath,
  problem,
  waiting,
  nothing,
  action,
  over,
  written,
  active,
  onLine,
  onBack,
  onGo,
}: Going & {
  file?: Sides;
  files: readonly Sides[];
  /** A turn can change a file more than once, and each change is shown. */
  inputs: readonly DiffInput[];
  previousPath?: string;
  problem?: string;
  waiting?: ReactNode;
  nothing: string;
  action?: ReactNode;
  /** Stays over the lines, such as what couldn’t be read about them. */
  over?: ReactNode;
  /** The review whose comments hang from the lines. */
  written?: Written;
  /** The line that is being commented on. */
  active?: DiffLineRef;
  onLine?: (line: DiffLineRef) => void;
}) {
  const wrap = useDiffLook((state) => state.wrap);
  const { bottom } = useSafeAreaInsets();
  const slash = path.lastIndexOf("/");
  const at = files.findIndex((item) => item.path === path);
  const previous = files[at - 1];
  const next = at < 0 ? undefined : files[at + 1];
  return (
    <>
      <PageHeader
        title={path.slice(slash + 1)}
        line={
          previousPath && previousPath !== path
            ? `Was ${previousPath}`
            : path.slice(0, Math.max(0, slash)) || undefined
        }
        onBack={onBack}
        actions={
          <>
            {file?.added || file?.removed ? (
              <ChangeCount added={file.added ?? 0} removed={file.removed ?? 0} />
            ) : null}
            <IconButton
              label="Wrap long lines"
              icon={WrapText}
              active={wrap}
              onPress={() => useDiffLook.setState({ wrap: !wrap })}
            />
          </>
        }
      />
      {problem ? <Notice tone="error" message={problem} className="m-3" /> : null}
      {over}
      {waiting ??
        (inputs.length ? (
          <Lines
            inputs={inputs}
            wrap={wrap}
            path={path}
            written={written}
            active={active}
            onLine={onLine}
          />
        ) : (
          <EmptyState
            title={nothing}
            mark={<Icon icon={FileDiff} size="leading" color="cream-muted" />}
          />
        ))}
      {files.length > 1 || action ? (
        <View
          style={{ paddingBottom: Math.max(bottom, 9) }}
          className="flex-row items-center gap-1 border-t-[0.5px] border-charcoal-border px-2 pt-2"
        >
          <IconButton
            label="Previous file"
            icon={ChevronLeft}
            disabled={!previous}
            onPress={() => previous && onGo(previous.path)}
          />
          <IconButton
            label="Next file"
            icon={ChevronRight}
            disabled={!next}
            onPress={() => next && onGo(next.path)}
          />
          <Text size="meta" tone="muted" className="flex-1 px-1 tabular-nums">
            {at < 0 ? "" : `${at + 1} of ${files.length}`}
          </Text>
          {action}
        </View>
      ) : null}
    </>
  );
}

type Written = { place: ReviewPlace; review: Review };

function Lines({
  inputs,
  wrap,
  path,
  written,
  active,
  onLine,
}: {
  inputs: readonly DiffInput[];
  wrap: boolean;
  path: string;
  written?: Written;
  active?: DiffLineRef;
  onLine?: (line: DiffLineRef) => void;
}) {
  const [shown, setShown] = useState(0);
  const input = inputs[Math.min(shown, inputs.length - 1)];
  const hideWhitespace = useDiffLook((state) => state.hideWhitespace);
  const rows = useDiffRows(input, hideWhitespace);
  const many = inputs.length > 1;
  const place = written?.place;
  const { notes, kept, staged } = written?.review ?? {};
  const hanging = useMemo(
    () => (kept && staged ? hangingNotes(rows, path, { notes, kept, staged }) : undefined),
    [kept, notes, path, rows, staged],
  );
  const note = useMemo(() => {
    if (!place || !hanging?.places.size) return undefined;
    return ({ side, line }: DiffLineRef) => {
      const items = hanging.places.get(`${side}${line}`);
      return items ? <LineNotes place={place} items={items} /> : null;
    };
  }, [hanging, place]);
  return (
    <DiffView
      key={shown}
      rows={rows}
      wrap={wrap}
      note={note}
      active={active}
      onLine={onLine}
      header={
        many ? (
          <View className="flex-row items-center gap-1 px-2 py-1.5">
            <IconButton
              label="Earlier change"
              icon={ChevronLeft}
              disabled={!shown}
              onPress={() => setShown(shown - 1)}
            />
            <Text
              size="meta"
              tone="muted"
              className="tabular-nums"
            >{`Change ${shown + 1} of ${inputs.length}`}</Text>
            <IconButton
              label="Later change"
              icon={ChevronRight}
              disabled={shown === inputs.length - 1}
              onPress={() => setShown(shown + 1)}
            />
          </View>
        ) : undefined
      }
      footer={
        !rows.length ? (
          <Text tone="muted" className="p-6 text-center">
            {hideWhitespace ? "Only spaces changed, and those are hidden" : "No lines changed"}
          </Text>
        ) : place && hanging?.rest.length ? (
          <View className="pt-3">
            <Text size="meta" tone="muted" className="px-4">
              On lines that aren’t shown here
            </Text>
            <LineNotes place={place} items={hanging.rest} />
          </View>
        ) : undefined
      }
    />
  );
}
