import {
  chatProof,
  reviewProofItem,
  type ChatProof,
  type ProofItem,
} from "@misty/agent-kit/build/proof";
import { Badge, Button, EmptyState, GroupRow, RowGroup, Text } from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Circle,
  CircleCheck,
  CircleSlash,
  CircleX,
  Film,
  FlaskConical,
  Image as Picture,
  LoaderCircle,
  type LucideIcon,
} from "lucide-react-native";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import type { Conversation } from "@/state/types";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { BuildList, BuildPage, Part, useChatBuild } from "./BuildPage";
import { checkBadge, checkLine, pictureLine } from "./proofWords";

/** What shows that a chat's work is right: its list, the commands that really ran, and pictures. */
export function ProofScreen({ route, navigation }: NativeStackScreenProps<Pages, "ChatProof">) {
  return (
    <BuildPage id={route.params.conversationId} title="Proof" onBack={navigation.goBack}>
      {(conversation) => <Proof conversation={conversation} navigation={navigation} />}
    </BuildPage>
  );
}

function Proof({
  conversation,
  navigation,
}: {
  conversation: Conversation;
  navigation: PagesNavigation;
}) {
  const chat = { conversation: conversation.id };
  const { computer, asked } = useChatBuild(conversation, "proof", "proof", (host) =>
    chatProof(chat, host),
  );
  const { doing, problem, run } = useDoing();
  const review = (item: ProofItem) =>
    void run(item.id, async () =>
      asked.take(
        await reviewProofItem(
          { ...chat, item_id: item.id, reviewed: !item.reviewed },
          computer?.id,
        ),
      ),
    );
  return (
    <BuildList
      conversation={conversation}
      title="Proof"
      label="Reading the proof"
      computer={computer}
      asked={asked}
      problem={problem}
      onBack={navigation.goBack}
    >
      {(proof) =>
        !proof.items.length && !proof.checks.length && !proof.pictures.length ? (
          <EmptyState
            title="No proof yet"
            line="Commands the agent runs to check its work show here, with its pictures and list."
          />
        ) : (
          <>
            {proof.items.length ? (
              <Part title="Checklist" count={proof.items.length}>
                {proof.items.map((item) => (
                  <Item
                    key={item.id}
                    item={item}
                    proof={proof}
                    busy={doing === item.id}
                    held={Boolean(doing)}
                    onReview={() => review(item)}
                  />
                ))}
              </Part>
            ) : null}
            {proof.checks.length ? (
              <Part title="Checks" count={proof.checks.length}>
                <RowGroup>
                  {proof.checks.map((check) => {
                    const badge = checkBadge(check);
                    return (
                      <GroupRow
                        key={check.id}
                        icon={FlaskConical}
                        label={check.label || check.command}
                        line={checkLine(check)}
                        lines={2}
                        end={<Badge {...badge} />}
                        spoken={badge.label}
                        onPress={() =>
                          navigation.navigate("ProofCheck", {
                            conversationId: conversation.id,
                            checkId: check.id,
                          })
                        }
                      />
                    );
                  })}
                </RowGroup>
              </Part>
            ) : null}
            {proof.pictures.length ? (
              <Part title="Pictures" count={proof.pictures.length}>
                <RowGroup>
                  {proof.pictures.map((picture) => (
                    <GroupRow
                      key={picture.id}
                      icon={picture.kind === "video" ? Film : Picture}
                      label={picture.label || (picture.kind === "video" ? "Recording" : "Picture")}
                      line={pictureLine(picture)}
                      lines={2}
                      onPress={() =>
                        navigation.navigate("ProofPicture", {
                          conversationId: conversation.id,
                          picture,
                        })
                      }
                    />
                  ))}
                </RowGroup>
              </Part>
            ) : null}
          </>
        )
      }
    </BuildList>
  );
}

/** How one line of the list stands, from the checks behind it and not from what the agent says. */
function stands(
  item: ProofItem,
  proof: ChatProof,
): { icon: LucideIcon; words: string; tone?: "danger" | "waiting" } {
  const checks = proof.checks.filter((check) => item.proof_ids.includes(check.id));
  const pictures = proof.pictures.filter((picture) => item.proof_ids.includes(picture.id));
  if (item.skipped) return { icon: CircleSlash, words: `Not done: ${item.skipped}` };
  if (checks.some((check) => check.state === "running"))
    return { icon: LoaderCircle, words: "Its check is running" };
  const failed = checks.filter((check) => check.state === "failed" || check.state === "timed_out");
  if (!item.done)
    return failed.length
      ? { icon: CircleX, words: "Its check failed", tone: "danger" }
      : { icon: Circle, words: "Not done yet" };
  if (item.stale)
    return {
      icon: CircleCheck,
      words: checks.length
        ? "Marked as done. No check passed on the code as it is now."
        : "Marked as done, without a check that shows it",
      tone: "waiting",
    };
  const shown = [
    ...checks.map((check) => check.label || check.command),
    ...pictures.map((picture) => picture.label || "Picture"),
  ];
  return { icon: CircleCheck, words: shown.length ? `Shown by ${shown.join(", ")}` : "Done" };
}

function Item({
  item,
  proof,
  busy,
  held,
  onReview,
}: {
  item: ProofItem;
  proof: ChatProof;
  busy: boolean;
  held: boolean;
  onReview: () => void;
}) {
  const { icon, words, tone } = stands(item, proof);
  return (
    <View className="gap-1 pb-2">
      <RowGroup>
        <GroupRow
          icon={icon}
          iconColor={tone === "danger" ? "danger" : undefined}
          label={item.label}
        />
      </RowGroup>
      <Text size="meta" tone={tone ?? "muted"} className="px-6">
        {words}
      </Text>
      <Button
        size="sm"
        variant={item.reviewed ? "secondary" : "quiet"}
        icon={item.reviewed ? CircleCheck : undefined}
        label={item.reviewed ? "You looked at it" : "I looked at it"}
        busy={busy}
        disabled={held}
        className="mx-5 self-start"
        onPress={onReview}
      />
    </View>
  );
}
