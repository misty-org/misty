import { ConfirmSheet, ProgressRow } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { bytesText, countText, partText } from "./file_words";
import { useCopies, type Copy } from "./copies";

/** The most that are listed over a page. */
const most = 3;

function lineOf({ state, done, total, counts, alone, problem, note }: Copy) {
  if (state === "failed") return problem;
  if (state === "done") return note;
  if (state === "waiting") return "Waits for the one before it.";
  let far = "";
  if (total && counts === "bytes") far = `${bytesText(done)} of ${bytesText(total)}. `;
  else if (total === 1) far = `${partText(done, total)}. `;
  else if (total) far = `${Math.floor(done)} of ${countText(total, "file")}. `;
  return `${far}${alone ? "You can close Misty, it goes on." : "Keep Misty open. It waits while you are in another app."}`;
}

/** The copies that are going on and the ones that failed. */
export function CopyRows({ last }: { /** It is at the very foot of its page, over the home bar. */ last?: boolean }) {
  const { bottom } = useSafeAreaInsets();
  const copies = useCopies((state) => state.copies);
  const [leaving, setLeaving] = useState<Copy>();
  const endOf = (copy: Copy) => {
    if (copy.state === "running" && copy.whole) return undefined;
    if (copy.state === "running" || copy.state === "waiting") return { label: "Stop", onPress: copy.end };
    return copy.loses ? { label: "Discard", onPress: () => setLeaving(copy) } : { label: "Dismiss", onPress: copy.end };
  };
  return (
    <>
      {copies.length ? (
        <View style={last ? { paddingBottom: Math.max(bottom, 4.5) } : undefined} className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg py-1">
          {copies.slice(-most).map((copy) => (
            <ProgressRow
              key={copy.id}
              label={copy.label}
              line={lineOf(copy)}
              part={copy.state === "running" && copy.total ? copy.done / copy.total : undefined}
              failed={copy.state === "failed"}
              end={endOf(copy)}
              action={copy.again ? { label: copy.again.label, onPress: copy.again.act } : undefined}
            />
          ))}
        </View>
      ) : null}
      <ConfirmSheet
        open={Boolean(leaving)}
        onClose={() => setLeaving(undefined)}
        title={leaving?.loses?.title ?? ""}
        body={leaving?.loses?.body}
        confirm="Discard"
        danger
        onConfirm={() => leaving?.end()}
      />
    </>
  );
}
