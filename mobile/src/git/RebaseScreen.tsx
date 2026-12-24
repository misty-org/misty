import { rebaseActions, type EditorRebaseAction } from "@misty/ui/review";
import type { ProjectGitRebaseStep } from "@misty/work/project/project_access";
import { ActionSheet, Badge, Button, cn, EmptyState, Field, IconButton, KeyboardPage, Notice, Press, Text, TextField } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ArrowDown, ArrowUp } from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import type { Pages } from "@/shell/pages";
import { GitPage } from "./GitPage";
import { useProjectRead } from "./project_reads";
import { useGit } from "./use_git";

const nameOf = (action: EditorRebaseAction) => rebaseActions.find((each) => each.value === action)?.label ?? action;

/** Plan a rebase: reorder, reword, fold or drop commits before Git replays them. */
export function RebaseScreen({ route, navigation }: NativeStackScreenProps<Pages, "GitRebase">) {
  const { project, branch } = route.params;
  const git = useGit(project);
  const [onto, setOnto] = useState(route.params.onto ?? "main");
  /** What the commits on the page were read for. */
  const [planned, setPlanned] = useState(onto);
  const read = useProjectRead(project, `rebase ${branch ?? ""} ${planned}`, async (access) => {
    const [plan, preview] = await Promise.all([access.gitRebasePlan(planned, branch), access.gitPreviewAction({ kind: "rebase", onto: planned, branch })]);
    return { plan, preview };
  });
  const [edited, setEdited] = useState<{ of: string; steps: ProjectGitRebaseStep[] }>();
  const [picking, setPicking] = useState<ProjectGitRebaseStep>();
  // What was changed belongs to exactly the commits it was changed from.
  const of = JSON.stringify([planned, read.answer?.plan.map((step) => step.sha)]);
  const steps = edited?.of === of ? edited.steps : (read.answer?.plan ?? []);
  const { preview } = read.answer ?? {};
  const put = (next: ProjectGitRebaseStep[]) => setEdited({ of, steps: next });
  const change = (sha: string, next: Partial<ProjectGitRebaseStep>) => put(steps.map((step) => (step.sha === sha ? { ...step, ...next } : step)));
  const move = (at: number, by: -1 | 1) => {
    const next = [...steps];
    const [moved] = next.splice(at, 1);
    if (moved) next.splice(at + by, 0, moved);
    put(next);
  };
  const folded = steps.filter((step) => step.action === "squash" || step.action === "fixup").length;
  const dropped = steps.filter((step) => step.action === "drop").length;
  const busy = Boolean(git.busy);
  const start = async () => {
    const ok = await git.run(
      async (access) => {
        const result = await access.gitRebaseStart(planned, steps, branch);
        return { said: result.outcome ?? `Rebased onto ${planned}.`, result };
      },
      { name: "rebase", changesFiles: true },
    );
    if (ok) navigation.goBack();
  };
  return (
    <GitPage project={project} git={git} title={preview?.title ?? "Rebase"} label="Reading the commits">
      <KeyboardPage
        foot={
          <View className="gap-2 border-t-[0.5px] border-charcoal-border px-3 pt-2.5">
            {folded + dropped ? <Text size="meta" tone="muted" className="px-1">{[folded && `${folded} folded`, dropped && `${dropped} dropped`].filter(Boolean).join(", ")}</Text> : null}
            <Button size="lg" variant="primary" label="Start rebase" busy={git.busy === "rebase"} disabled={busy || onto.trim() !== planned || !steps.length || Boolean(preview?.blocked)} onPress={() => void start()} />
          </View>
        }
      >
        <ScrollView className="flex-1" contentContainerClassName="grow gap-3 p-3" keyboardShouldPersistTaps="handled">
          <Field label="Rebase onto a branch or commit" value={onto} autoCapitalize="none" autoCorrect={false} onChangeText={setOnto} onSubmitEditing={() => setPlanned(onto.trim() || planned)} />
          {onto.trim() !== planned ? <Button label="Load commits" disabled={!onto.trim()} onPress={() => setPlanned(onto.trim())} /> : null}
          {read.problem ? <Notice tone="error" message={read.problem} action={{ label: "Try again", onPress: () => void read.reload() }} /> : null}
          {preview?.blocked ? <Notice tone="error" message={preview.blocked} /> : null}
          {preview && steps.length ? [preview.summary, ...preview.warnings].filter(Boolean).map((line) => <Text key={line} size="meta" tone="muted" className="px-1">{line}</Text>) : null}
          {steps.map((step, at) => {
            const out = step.action === "drop";
            const into = step.action === "squash" || step.action === "fixup";
            return (
              <View key={step.sha} className={cn("gap-2 rounded-xl bg-row-hover p-2", into && "ml-5", out && "opacity-60")}>
                <View className="flex-row items-center gap-1">
                  <Press accessibilityLabel={`${step.subject}, ${nameOf(step.action)}`} accessibilityHint="Changes what happens to this commit" disabled={busy} wash="rounded-lg bg-row-active" className="min-h-10 min-w-0 flex-1 justify-center gap-1 rounded-lg px-1.5 py-1" onPress={() => setPicking(step)}>
                    <Text className={out ? "line-through" : undefined}>{step.subject}</Text>
                    <View className="flex-row items-center gap-2">
                      <Badge label={nameOf(step.action)} tone={step.action === "pick" ? undefined : out ? "red" : "amber"} />
                      <Text mono size="caption" tone="muted">{step.shortSha}</Text>
                    </View>
                  </Press>
                  <IconButton label={`Move ${step.shortSha} up`} icon={ArrowUp} disabled={busy || at === 0} onPress={() => move(at, -1)} />
                  <IconButton label={`Move ${step.shortSha} down`} icon={ArrowDown} disabled={busy || at === steps.length - 1} onPress={() => move(at, 1)} />
                </View>
                {step.action === "reword" ? <TextField multiline label={`New message for ${step.shortSha}`} value={step.newMessage ?? step.message} onChangeText={(newMessage) => change(step.sha, { newMessage })} /> : null}
              </View>
            );
          })}
          {read.answer && !steps.length ? <EmptyState title="No commits to replay" line={`${branch ?? "This branch"} has nothing that ${planned} doesn’t have.`} /> : null}
          {!read.answer && !read.problem ? <Text tone="muted" className="p-6 text-center">Reading the commits</Text> : null}
        </ScrollView>
      </KeyboardPage>
      <ActionSheet
        open={Boolean(picking)}
        onClose={() => setPicking(undefined)}
        label="What to do with this commit"
        rows={rebaseActions.map(({ value, label }) => ({
          label,
          detail: details[value],
          selected: picking?.action === value,
          onPress: () => picking && change(picking.sha, { action: value, newMessage: value === "reword" ? (picking.newMessage ?? picking.message) : picking.newMessage }),
        }))}
      />
    </GitPage>
  );
}

const details: Record<EditorRebaseAction, string> = {
  pick: "Keeps it",
  reword: "Changes its message",
  edit: "Stops there",
  squash: "Joins it to the one before",
  fixup: "Joins it without its message",
  drop: "Leaves it out",
};
