import { Button, ConfirmSheet, Notice, RowGroup, SwitchRow, Text } from "@misty-ui/mobile";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { phoneWord } from "@/app/shell/thisPhone";
import { postBatch, setBatch, unstage, type Review, type ReviewPlace } from "./reviewStore";

type Props = { place: ReviewPlace; review: Review };
const waiting = (count: number) =>
  count === 1 ? "1 comment isn’t posted yet" : `${count} comments aren’t posted yet`;

/** Whether comments on a merge request can be held and posted together. */
export const canBatch = ({ place, review }: Props) =>
  place.pull.open && Boolean(review.snapshot?.gitlab);

/** The comments that are waiting to go out together, over a file they can be on. */
export function BatchBar({ place, review }: Props) {
  const { staged } = review;
  const { doing, problem, run } = useDoing();
  const [clearing, setClearing] = useState(false);
  if (!staged.length) return null;
  return (
    <View className="gap-2 border-b-[0.5px] border-charcoal-border px-3 py-2">
      {problem ? <Notice tone="error" message={problem} /> : null}
      <Text size="meta" tone="muted" className="px-1">
        {waiting(staged.length)}
      </Text>
      <View className="flex-row justify-end gap-2">
        <Button
          variant="quiet"
          label="Clear"
          disabled={Boolean(doing)}
          onPress={() => setClearing(true)}
        />
        <Button
          variant="primary"
          label={`Submit review (${staged.length})`}
          busy={Boolean(doing)}
          onPress={() => void run("submit", () => postBatch(place))}
        />
      </View>
      <ConfirmSheet
        open={clearing}
        onClose={() => setClearing(false)}
        title="Clear these comments?"
        body={`${waiting(staged.length)}. They are only on this ${phoneWord}, so they can’t be brought back.`}
        confirm="Clear"
        danger
        onConfirm={() => unstage(place, staged)}
      />
    </View>
  );
}

/** Turns the batch on for a merge request. */
export function BatchSwitch({ place, review }: Props) {
  return (
    <View>
      <RowGroup note="Comments on lines wait until you submit them together.">
        <SwitchRow label="Batch review" on={review.batch} onChange={(on) => setBatch(place, on)} />
      </RowGroup>
      <BatchBar place={place} review={review} />
    </View>
  );
}
