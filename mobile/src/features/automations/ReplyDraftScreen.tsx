import {
  dropReplyDraft,
  replyDrafts,
  replyPlaces,
  restoreReplyDraft,
  sendReplyDraft,
  setReplyPlace,
} from "@misty/agent-kit/build/triggers";
import {
  Button,
  ButtonPair,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  Notice,
  RowGroup,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { ExternalLink, MessagesSquare } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/state/asked";
import { useBuild } from "@/state/buildFollow";
import { reasonOf } from "@/state/reason";
import { useStore } from "@/state/store";
import { openWebLink } from "@/state/webLink";
import { say } from "@/features/settings/notices/passing";
import { AskedPage } from "@/features/build/repository/AskedPage";
import type { Pages } from "@/app/shell/pages";
import { atText } from "./automationWords";

/** An agent's answer to Slack or Linear, to read, change and send. Nothing is posted until the person does. */
export function ReplyDraftScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "ReplyDraft">) {
  const { computerId, id } = route.params;
  const computer = useStore((state) => state.computers.find((item) => item.id === computerId));
  const conversations = useStore((state) => state.conversations);
  const asked = useBuild(computer, "triggers", `draft ${id}`, async (host) => {
    const [drafts, places] = await Promise.all([replyDrafts(host), replyPlaces(host)]);
    const draft = drafts.find((item) => item.id === id);
    return {
      draft,
      place: places.find((item) => item.account === draft?.account && item.place === draft.place),
    };
  });
  const [typed, setTyped] = useState<string>();
  const { doing, problem, run } = useDoing();
  return (
    <AskedPage
      title="Answer to send"
      line={computer?.name}
      onBack={navigation.goBack}
      label="Reading the answer"
      computer={computer}
      nowhere="Its computer was removed"
      asked={asked}
      problem={problem}
    >
      {({ draft, place }) => {
        if (!draft) return <EmptyState title="It was sent or dropped already" />;
        const text = typed ?? draft.text;
        const chat = conversations.find((item) => item.id === draft.chat);
        return (
          <FormBody
            contentStyle={{ paddingTop: 13.5, paddingBottom: 18, gap: 16 }}
            footClassName="px-3"
            foot={
              <ButtonPair>
                {[
                  <Button
                    key="drop"
                    size="lg"
                    label="Discard"
                    busy={doing === "drop"}
                    disabled={Boolean(doing)}
                    onPress={() =>
                      void run("drop", async () => {
                        await dropReplyDraft(id, computerId);
                        navigation.goBack();
                        say({
                          id: `draft ${id}`,
                          message: "Answer discarded",
                          action: {
                            label: "Undo",
                            onPress: () =>
                              void restoreReplyDraft(id, computerId).catch((reason: unknown) =>
                                say({
                                  id: `draft ${id}`,
                                  tone: "error",
                                  message: reasonOf(reason),
                                }),
                              ),
                          },
                        });
                      })
                    }
                  />,
                  <Button
                    key="send"
                    size="lg"
                    variant="primary"
                    label="Send"
                    busy={doing === "send"}
                    disabled={Boolean(doing) || !text.trim()}
                    onPress={() =>
                      void run("send", async () => {
                        await sendReplyDraft(id, text, computerId);
                        navigation.goBack();
                        say({
                          id: `draft ${id}`,
                          message: `Sent to ${draft.placeName ?? draft.place}`,
                        });
                      })
                    }
                  />,
                ]}
              </ButtonPair>
            }
          >
            <View className="gap-1 px-4">
              <Text weight="medium">{draft.title}</Text>
              <Text
                size="meta"
                tone="muted"
              >{`For ${draft.placeName ?? draft.place}, ${atText(draft.at)}`}</Text>
            </View>
            {draft.why ? <Notice tone="error" message={draft.why} className="mx-3" /> : null}
            <View className="px-3">
              <Field
                multiline
                label="Answer"
                value={text}
                onChangeText={setTyped}
                className="min-h-40"
              />
            </View>
            <RowGroup>
              {place ? (
                <SwitchRow
                  label={`Reply by itself in ${place.name}`}
                  line="Later answers there are sent without asking you."
                  lines={2}
                  on={place.replies}
                  disabled={Boolean(doing)}
                  onChange={(replies) =>
                    void run("place", async () => {
                      await setReplyPlace(place, replies, computerId);
                      asked.reload();
                    })
                  }
                />
              ) : null}
              {chat ? (
                <GroupRow
                  icon={MessagesSquare}
                  label="Open the chat"
                  onPress={() => navigation.navigate("Conversation", { id: chat.id })}
                />
              ) : null}
              {draft.url ? (
                <GroupRow
                  icon={ExternalLink}
                  label="Open where it was asked"
                  acts
                  onPress={() => void run("link", () => openWebLink(draft.url ?? ""))}
                />
              ) : null}
            </RowGroup>
          </FormBody>
        );
      }}
    </AskedPage>
  );
}
