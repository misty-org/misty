import {
  buildCollapsedProposedPlanPreviewMarkdown,
  buildProposedPlanMarkdownFilename,
  normalizePlanMarkdownForExport,
} from "@misty/agent-kit/plans/proposedPlan";
import { planStatus, planTitle, settledPlan } from "@misty/agent-kit/plans/planReview";
import type { ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { ActionSheet, Button, Markdown, PlanCard, afterSheet } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy, FilePlus } from "lucide-react-native";
import { useMemo, useState } from "react";
import { askWorkspace } from "@/state/asked";
import { NameSheet } from "@/app/shell/NameSheet";
import { EditPlanSheet } from "./EditPlanSheet";

const copy = (text: string) => void Clipboard.setStringAsync(text);
/** A plan with more lines than this starts folded, showing half of them. */
const longest = 10;

/** Puts a plan in a new file of the workspace. The computer refuses a name that is taken. */
async function savePlan(workspaceId: string, name: string, markdown: string) {
  if (!/^[\p{L}\p{M}\p{N}_][\p{L}\p{M}\p{N}_. -]*\.md$/iu.test(name))
    throw new Error("Enter a Markdown filename ending in .md, without a folder.");
  await askWorkspace(workspaceId, "workspace.files.change", {
    change: { action: "createFile", path: name },
  });
  const { revision = "" } = await askWorkspace(workspaceId, "workspace.files.read", { path: name });
  await askWorkspace(workspaceId, "workspace.files.save", {
    path: name,
    revision,
    edits: [{ at: 0, remove: 0, insert: normalizePlanMarkdownForExport(markdown) }],
  });
}

export type PlanAnswers = {
  /** An answer is on its way. */
  busy: boolean;
  onApprove: () => void;
  onChange: () => void;
  /** Sends the plan back as the person changed it. Answers whether it went out. */
  onEdit: (note: string) => Promise<boolean>;
};

/** A plan the agent wrote. While it waits, its answers are on the card. */
export function PlanReview({
  item,
  ended,
  answers,
  workspaceId,
}: {
  item: ItemOf<"proposed_plan">;
  ended: boolean;
  /** Left out while the plan can't be answered from here. */
  answers?: PlanAnswers;
  /** Where the plan can be saved. */
  workspaceId?: string;
}) {
  const [open, setOpen] = useState<"more" | "edit" | "save">();
  const close = () => setOpen(undefined);
  const status = planStatus(item, ended);
  const writing = !ended && (item.streaming || status === "draft");
  const waits = !writing && status === "awaiting_review";
  // The title is on the card, so the text under it starts after it.
  const text = useMemo(() => item.markdown.replace(/^\s*#[^\n]*\n+/, ""), [item.markdown]);
  const long = text.split("\n").filter((line) => line.trim()).length > longest;
  // The button under it already says there is more.
  const start = useMemo(
    () =>
      long
        ? buildCollapsedProposedPlanPreviewMarkdown(text, { maxLines: longest / 2 }).replace(
            /\n*(\.{3}|…)\s*$/,
            "",
          )
        : text,
    [long, text],
  );
  const { busy, onApprove, onChange, onEdit } = answers ?? {};
  return (
    <>
      <PlanCard
        title={planTitle(item.markdown)}
        status={writing ? "Writing" : waits ? undefined : (settledPlan[status] ?? status)}
        long={long}
        onMore={() => setOpen("more")}
        actions={
          waits && onApprove ? (
            <>
              <Button
                size="lg"
                variant="quiet"
                label="Edit"
                disabled={busy}
                onPress={() => setOpen("edit")}
              />
              <Button
                size="lg"
                variant="quiet"
                label="Request changes"
                disabled={busy}
                onPress={onChange}
              />
              <Button size="lg" variant="primary" label="Approve" busy={busy} onPress={onApprove} />
            </>
          ) : undefined
        }
      >
        {(whole) => <Markdown text={whole ? text : start} onCopy={copy} />}
      </PlanCard>
      <ActionSheet
        open={open === "more"}
        onClose={close}
        label="Plan"
        rows={[
          { label: "Copy as Markdown", icon: Copy, onPress: () => copy(item.markdown) },
          ...(workspaceId && !writing
            ? [
                {
                  label: "Save to the workspace",
                  icon: FilePlus,
                  onPress: () => afterSheet(() => setOpen("save")),
                },
              ]
            : []),
        ]}
      />
      {workspaceId ? (
        <NameSheet
          keeps
          open={open === "save"}
          onClose={close}
          title="Save the plan"
          start={buildProposedPlanMarkdownFilename(item.markdown)}
          confirm="Save"
          limit={255}
          onConfirm={(name) => savePlan(workspaceId, name, item.markdown)}
        />
      ) : null}
      {onEdit && waits ? (
        <EditPlanSheet
          key={item.markdown}
          open={open === "edit"}
          markdown={item.markdown}
          onClose={close}
          onSend={onEdit}
        />
      ) : null}
    </>
  );
}
