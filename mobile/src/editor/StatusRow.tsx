import { folderOf, nameOf } from "@misty/work/files/workspace_files";
import { useAgentReviewStore } from "@misty/work/project/agent_review_store";
import { selectTargetDiagnostics, useEditorDiagnosticsStore, type EditorDiagnosticSeverity } from "@misty/work/project/editor_diagnostics_store";
import { BottomSheet, Button, ButtonPair, ConfirmSheet, ExplorerRow, GroupRow, Icon, Notice, Press, RowGroup, Text, type ThemeColor } from "@misty/ui-native";
import { CircleX, Info, SquarePen, TriangleAlert, type LucideIcon } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { projectChanged } from "@/git/project_reads";
import { kindOf } from "@/library/kinds";
import { documents } from "./documents";
import { openInEditor } from "./open_tabs";

const marks: Record<EditorDiagnosticSeverity, { icon: LucideIcon; color: ThemeColor; label: string }> = {
  error: { icon: CircleX, color: "state-failed", label: "Error" },
  warning: { icon: TriangleAlert, color: "state-waiting", label: "Warning" },
  info: { icon: Info, color: "cream-muted", label: "Note" },
};
const counted = (count: number, one: string, many: string) => `${count} ${count === 1 ? one : many}`;

/** The files of a project with edits by an agent that nobody has decided about. */
function useReviews(project: string) {
  const reviews = useAgentReviewStore((state) => state.reviews);
  return useMemo(() => {
    const top = `${project.replace(/[\\/]+$/, "")}`;
    return [...reviews.values()]
      .filter(({ path }) => path.startsWith(top) && /[\\/]/.test(path[top.length] ?? ""))
      .map((review) => ({ ...review, relative: path(review.path, top) }))
      .sort((a, b) => a.relative.localeCompare(b.relative));
  }, [project, reviews]);
}
const path = (file: string, top: string) => file.slice(top.length + 1).replaceAll("\\", "/");

/** Agents' edits to look at and problems in the code, over the Editor's areas. It isn't there when there are none. */
export function StatusRow({ project, computer }: { project: string; computer: string }) {
  const reviews = useReviews(project);
  const byTarget = useEditorDiagnosticsStore((state) => state.byTarget);
  const problems = useMemo(() => selectTargetDiagnostics(byTarget, project), [byTarget, project]);
  const [sheet, setSheet] = useState<"edits" | "problems">();
  const [undoing, setUndoing] = useState(false);
  const errors = problems.filter((item) => item.severity === "error").length;
  const close = () => setSheet(undefined);
  const undoAll = async () => {
    const stuck: string[] = [];
    for (const { relative } of reviews) await documents.undoAgentEdits(project, relative).catch((error: unknown) => stuck.push(`${nameOf(relative)}: ${error instanceof Error ? error.message : String(error)}`));
    projectChanged(project);
    if (stuck.length) throw new Error(stuck.join("\n"));
  };
  if (!reviews.length && !problems.length) return null;
  return (
    <>
      <View className="flex-row flex-wrap gap-1.5 border-b-[0.5px] border-charcoal-border px-3 py-1.5">
        {reviews.length ? (
          <Press hitSlop={5} accessibilityLabel={`${counted(reviews.length, "file", "files")} with edits by agents to look at`} wash="rounded-lg bg-control-active" className="min-h-8 flex-row items-center gap-1.5 rounded-lg bg-row-active px-2.5" onPress={() => setSheet("edits")}>
            <Icon icon={SquarePen} size="detail" color="cream-bright" />
            <Text size="meta" weight="medium">{`${counted(reviews.length, "file", "files")} to review`}</Text>
          </Press>
        ) : null}
        {problems.length ? (
          <Press hitSlop={5} accessibilityLabel={counted(problems.length, "problem in the code", "problems in the code")} wash="rounded-lg bg-control-active" className="min-h-8 flex-row items-center gap-1.5 rounded-lg bg-row-active px-2.5" onPress={() => setSheet("problems")}>
            <Icon icon={errors ? CircleX : TriangleAlert} size="detail" color={errors ? "state-failed" : "state-waiting"} />
            <Text size="meta" weight="medium">{errors ? counted(errors, "error", "errors") : counted(problems.length, "problem", "problems")}</Text>
          </Press>
        ) : null}
      </View>
      <BottomSheet
        full
        open={sheet === "edits"}
        onClose={close}
        title="Edits by agents"
        footer={
          <ButtonPair className="px-3 pt-3">
            <Button size="lg" label="Undo all" onPress={() => { close(); setUndoing(true); }} />
            <Button size="lg" variant="primary" label="Keep all" onPress={() => { for (const review of reviews) documents.keepAgentEdits(review.path); close(); }} />
          </ButtonPair>
        }
      >
        <Notice message="Agents’ edits are already in the files, so their tests can run. Keep them, or take them back." className="mx-3 mb-2" />
        {reviews.map((review) => (
          <ExplorerRow
            key={review.path}
            name={nameOf(review.relative)}
            kind={kindOf(review.relative)}
            folder={[folderOf(review.relative), review.text === null ? "Deleted" : review.base === null ? "New file" : counted(review.changes, "change", "changes")].filter(Boolean).join(" · ")}
            onPress={() => { close(); openInEditor(project, review.relative); }}
          />
        ))}
      </BottomSheet>
      <BottomSheet full open={sheet === "problems"} onClose={close} title="Problems">
        <RowGroup note="In the files that are open, and what they use.">
          {problems.map((item) => {
            const { icon, color, label } = marks[item.severity];
            return <GroupRow key={item.id} acts icon={icon} iconColor={color} label={item.message} line={`${item.path}, line ${item.line}${item.source ? ` · ${item.source}` : ""}`} lines={3} spoken={label} onPress={() => { close(); openInEditor(project, item.path, item.line); }} />;
          })}
        </RowGroup>
      </BottomSheet>
      <ConfirmSheet open={undoing} onClose={() => setUndoing(false)} title={`Undo the edits in ${counted(reviews.length, "file", "files")}?`} body={`What agents changed is taken out on ${computer}. What you typed, and edits you kept, stay.`} confirm="Undo all" danger onConfirm={undoAll} />
    </>
  );
}
