import { ConfirmSheet, NavRow, Icon, ProgressRow } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { ArrowDownUp } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import type { PagesNavigation } from "@/shell/pages";
import { useCopies, type Copy } from "./copy_list";
import { bytesText, countText, partText } from "./file_words";

/** The most that are listed over a page. */
const most = 3;

export function lineOf({ state, done, total, counts, alone, problem, note }: Copy, held: boolean) {
  if (state === "failed") return problem;
  if (state === "done") return note;
  if (state === "waiting") return held ? "Waits until you let the list go on." : "Waits for the one before it.";
  let far = "";
  if (total && counts === "bytes") far = `${bytesText(done)} of ${bytesText(total)}. `;
  else if (total === 1) far = `${partText(done, total)}. `;
  else if (total) far = `${Math.floor(done)} of ${countText(total, "file")}. `;
  if (state === "paused") return `${far}Paused. A file that is on its way still gets there.`;
  return `${far}${alone ? "You can close Misty, it goes on." : "Keep Misty open. It waits while you are in another app."}`;
}

/** One copy, with what can be done about it. */
export function CopyRow({ copy, onDiscard, rests }: { copy: Copy; /** Asks before something would be lost. */ onDiscard: (copy: Copy) => void; /** Offers to pause it. */ rests?: boolean }) {
  const held = useCopies((state) => state.held);
  const { state, whole, end, loses, again, rest } = copy;
  const going = state === "running" || state === "waiting" || state === "paused";
  const ends = state === "running" && whole ? undefined : going ? { label: "Stop", onPress: end } : loses ? { label: "Discard", onPress: () => onDiscard(copy) } : { label: "Dismiss", onPress: end };
  const pause = rests && rest && going && !held ? { label: state === "paused" ? "Resume" : "Pause", onPress: () => rest(state !== "paused") } : undefined;
  return (
    <ProgressRow
      label={copy.label}
      line={lineOf(copy, held)}
      part={(state === "running" || state === "paused") && copy.total ? copy.done / copy.total : undefined}
      failed={state === "failed"}
      end={ends}
      action={again ? { label: again.label, onPress: again.act } : pause}
    />
  );
}

/** Asks before a copy that would lose something leaves the list. */
export function DiscardSheet({ copy, onClose }: { copy?: Copy; onClose: () => void }) {
  return <ConfirmSheet open={Boolean(copy)} onClose={onClose} title={copy?.loses?.title ?? ""} body={copy?.loses?.body} confirm="Discard" danger onConfirm={() => copy?.end()} />;
}

/** The copies that are going on and the ones that failed. */
export function CopyRows({ last }: { /** It is at the very foot of its page, over the home bar. */ last?: boolean }) {
  const { bottom } = useSafeAreaInsets();
  const navigation = useNavigation<PagesNavigation>();
  const copies = useCopies((state) => state.copies);
  const [leaving, setLeaving] = useState<Copy>();
  return (
    <>
      {copies.length ? (
        <View style={last ? { paddingBottom: Math.max(bottom, 4.5) } : undefined} className="border-t-[0.5px] border-charcoal-border bg-charcoal-bg py-1">
          {copies.slice(-most).map((copy) => (
            <CopyRow key={copy.id} copy={copy} onDiscard={setLeaving} />
          ))}
          {copies.length > most ? (
            <NavRow mark={<Icon icon={ArrowDownUp} color="cream-muted" />} label={`See all ${copies.length} transfers`} onPress={() => navigation.navigate("FilesTransfers")} />
          ) : null}
        </View>
      ) : null}
      <DiscardSheet copy={leaving} onClose={() => setLeaving(undefined)} />
    </>
  );
}
