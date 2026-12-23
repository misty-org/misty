import { buildCollapsedProposedPlanPreviewMarkdown } from "@misty/work/plans/proposed_plan";
import { planStatus, planTitle, settledPlan } from "@misty/work/plans/plan_review";
import type { ItemOf } from "@misty/work/turns/turn_item_types";
import { ActionSheet, Button, Markdown, PlanCard } from "@misty/ui-native";
import * as Clipboard from "expo-clipboard";
import { Copy } from "lucide-react-native";
import { useMemo, useState } from "react";

const copy = (text: string) => void Clipboard.setStringAsync(text);
/** A plan with more lines than this starts folded, showing half of them. */
const longest = 10;

/** A plan the agent wrote. While it waits, its answers are on the card. */
export function PlanReview({
  item,
  ended,
  busy,
  onApprove,
  onChange,
}: {
  item: ItemOf<"proposed_plan">;
  ended: boolean;
  /** An answer is on its way. */
  busy?: boolean;
  /** Left out while the plan can't be answered from here. */
  onApprove?: () => void;
  onChange?: () => void;
}) {
  const [more, setMore] = useState(false);
  const status = planStatus(item, ended);
  const writing = !ended && (item.streaming || status === "draft");
  const waits = !writing && status === "awaiting_review";
  // The title is on the card, so the text under it starts after it.
  const text = useMemo(() => item.markdown.replace(/^\s*#[^\n]*\n+/, ""), [item.markdown]);
  const long = text.split("\n").filter((line) => line.trim()).length > longest;
  // The button under it already says there is more.
  const start = useMemo(
    () => (long ? buildCollapsedProposedPlanPreviewMarkdown(text, { maxLines: longest / 2 }).replace(/\n*(\.{3}|…)\s*$/, "") : text),
    [long, text],
  );
  return (
    <>
      <PlanCard
        title={planTitle(item.markdown)}
        status={writing ? "Writing" : waits ? undefined : (settledPlan[status] ?? status)}
        long={long}
        onMore={() => setMore(true)}
        actions={
          waits && onApprove ? (
            <>
              <Button size="lg" variant="quiet" label="Request changes" disabled={busy} onPress={onChange} />
              <Button size="lg" variant="primary" label="Approve" busy={busy} onPress={onApprove} />
            </>
          ) : undefined
        }
      >
        {(whole) => <Markdown text={whole ? text : start} onCopy={copy} />}
      </PlanCard>
      <ActionSheet open={more} onClose={() => setMore(false)} label="Plan" rows={[{ label: "Copy as Markdown", icon: Copy, onPress: () => copy(item.markdown) }]} />
    </>
  );
}
