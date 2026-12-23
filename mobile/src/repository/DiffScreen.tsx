import type { DiffSource } from "@misty/work/git/repository_requests";
import type { WorkingTreeArea } from "@misty/work/git/working_tree";
import { turnReviewFiles } from "@misty/work/turns/turn_review";
import type { DiffInput } from "@misty/ui/review";
import { Button, ChangeCount, DiffView, EmptyState, Icon, IconButton, Notice, PageHeader, PaneLoading, Text, useDiffRows } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ChevronLeft, ChevronRight, FileDiff, WrapText } from "lucide-react-native";
import { useMemo, useState, type ReactNode } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { create } from "zustand";
import { askWorkspace, useAsked, useDoing, workspaceGone } from "@/model/asked";
import { useStore } from "@/model/store";
import { readTurn } from "@/model/turn_reading";
import type { Pages } from "@/shell/pages";
import { useWorkspace } from "./AskedPage";

/** Whether long lines wrap, on every page that shows a diff. */
const useWrap = create<{ wrap: boolean }>(() => ({ wrap: true }));

type Sides = { path: string; added?: number; removed?: number };

export function DiffScreen({ route, navigation }: NativeStackScreenProps<Pages, "Diff">) {
  const { params } = route;
  const go = (path: string) => navigation.setParams({ path });
  return (
    <View className="flex-1 bg-charcoal-bg">
      {"workspaceId" in params ? (
        <InRepository key={params.path} {...params} onBack={navigation.goBack} onGo={go} />
      ) : (
        <InTurn key={params.path} {...params} onBack={navigation.goBack} onGo={go} />
      )}
    </View>
  );
}

type Going = { path: string; onBack: () => void; onGo: (path: string) => void };

function InRepository({ workspaceId, source, path, onBack, onGo }: Going & { workspaceId: string; source: DiffSource }) {
  const { computer } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "git.diff", { workspace: workspaceId, source, path });
  const all = useAsked(computer?.id, "git.diff", { workspace: workspaceId, source });
  const { doing, problem, run } = useDoing();
  const file = asked.answer?.files[0];
  const files = all.answer?.files ?? [];
  const inputs = useMemo(() => (file?.patch ? [{ path, patch: file.patch, previousPath: file.previousPath ?? undefined }] : []), [file, path]);
  const area: WorkingTreeArea | undefined = source.kind !== "working" || source.scope === "base" ? undefined : source.scope === "staged" ? "staged" : "unstaged";
  // Once it is staged, the next file takes its place, so a review goes on.
  const stage = () =>
    void run("stage", async () => {
      const at = files.findIndex((each) => each.path === path);
      const next = files[at + 1] ?? files[at - 1];
      await askWorkspace(workspaceId, "git.stage", { paths: [path], undo: area === "staged" });
      if (next) onGo(next.path);
      else onBack();
    });
  const why = computer?.online === false ? `${computer.name} is asleep or offline. This is read from it, so it has to be awake.` : asked.problem;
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
      waiting={!computer ? <EmptyState title={workspaceGone} /> : asked.answer ? undefined : <PaneLoading label="Reading the changes" problem={why} onRetry={() => void asked.reload()} />}
      nothing={file ? (file.tooLarge ? "Too much changed to show here" : "No text preview available") : "This file isn’t changed anymore"}
      action={area && file ? <Button label={area === "staged" ? "Unstage" : "Stage"} busy={doing === "stage"} onPress={stage} /> : undefined}
    />
  );
}

/** What a turn did to a file as it was recorded then. It is readable while the computer sleeps. */
function InTurn({ conversationId, runId, path, onBack, onGo }: Going & { conversationId: string; runId: string }) {
  const turn = useStore((state) => state.conversations.find((item) => item.id === conversationId)?.turns.find((item) => item.run.id === runId));
  const files = useMemo(() => {
    if (!turn) return [];
    const { body } = readTurn(turn);
    return turnReviewFiles(body.changes, body.items);
  }, [turn]);
  const file = files.find((item) => item.path === path);
  return <FileChanges path={path} file={file} files={files} inputs={file?.changes ?? []} onBack={onBack} onGo={onGo} nothing="The lines of this change weren’t kept" />;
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
}) {
  const { wrap } = useWrap();
  const { bottom } = useSafeAreaInsets();
  const slash = path.lastIndexOf("/");
  const at = files.findIndex((item) => item.path === path);
  const previous = files[at - 1];
  const next = at < 0 ? undefined : files[at + 1];
  return (
    <>
      <PageHeader
        title={path.slice(slash + 1)}
        line={previousPath && previousPath !== path ? `Was ${previousPath}` : path.slice(0, Math.max(0, slash)) || undefined}
        onBack={onBack}
        actions={
          <>
            {file?.added || file?.removed ? <ChangeCount added={file.added ?? 0} removed={file.removed ?? 0} /> : null}
            <IconButton label="Wrap long lines" icon={WrapText} active={wrap} onPress={() => useWrap.setState({ wrap: !wrap })} />
          </>
        }
      />
      {problem ? <Notice tone="error" message={problem} className="m-3" /> : null}
      {waiting ?? (inputs.length ? <Lines inputs={inputs} wrap={wrap} /> : <EmptyState title={nothing} mark={<Icon icon={FileDiff} size="leading" color="cream-muted" />} />)}
      {files.length > 1 || action ? (
        <View style={{ paddingBottom: Math.max(bottom, 9) }} className="flex-row items-center gap-1 border-t-[0.5px] border-charcoal-border px-2 pt-2">
          <IconButton label="Previous file" icon={ChevronLeft} disabled={!previous} onPress={() => previous && onGo(previous.path)} />
          <IconButton label="Next file" icon={ChevronRight} disabled={!next} onPress={() => next && onGo(next.path)} />
          <Text size="meta" tone="muted" className="flex-1 px-1 tabular-nums">{at < 0 ? "" : `${at + 1} of ${files.length}`}</Text>
          {action}
        </View>
      ) : null}
    </>
  );
}

function Lines({ inputs, wrap }: { inputs: readonly DiffInput[]; wrap: boolean }) {
  const [shown, setShown] = useState(0);
  const input = inputs[Math.min(shown, inputs.length - 1)];
  const rows = useDiffRows(input);
  const many = inputs.length > 1;
  return (
    <DiffView
      key={shown}
      rows={rows}
      wrap={wrap}
      header={
        many ? (
          <View className="flex-row items-center gap-1 px-2 py-1.5">
            <IconButton label="Earlier change" icon={ChevronLeft} disabled={!shown} onPress={() => setShown(shown - 1)} />
            <Text size="meta" tone="muted" className="tabular-nums">{`Change ${shown + 1} of ${inputs.length}`}</Text>
            <IconButton label="Later change" icon={ChevronRight} disabled={shown === inputs.length - 1} onPress={() => setShown(shown + 1)} />
          </View>
        ) : undefined
      }
      footer={rows.length ? undefined : <Text tone="muted" className="p-6 text-center">No lines changed</Text>}
    />
  );
}
