import {
  saidOf,
  waitingMessages,
  type SharedBuildDoes,
  type SharedBuildTogether,
} from "@misty/live/spaces/sharedBuildWork";
import {
  Button,
  GroupRow,
  IconButton,
  Notice,
  QuestionPanel,
  RowGroup,
  Text,
  TypingLine,
} from "@misty-ui/mobile";
import { X } from "lucide-react-native";
import { ScrollView, View } from "react-native";
import { Face } from "@/features/spaces/chats/Face";
import { useAgents } from "@/state/agentStore";
import { useDoing } from "@/state/asked";
import { me } from "@/state/chatStore";
import { MessageBox } from "@/app/shell/MessageBox";
import { usePersonOf } from "./people";

const oneLine = (text: string) => text.replace(/\s+/g, " ").trim();

const typingWords = (names: readonly string[]) =>
  !names.length
    ? undefined
    : names.length === 1
      ? `${names[0]} is typing…`
      : names.length === 2
        ? `${names[0]} and ${names[1]} are typing…`
        : `${names[0]}, ${names[1]} and ${names.length - 2} others are typing…`;

/** Who did what in a shared chat, newest first. */
export function SharedBuildHistory({ together }: { together?: SharedBuildTogether }) {
  const personOf = usePersonOf();
  if (!together?.actions.length) return null;
  return (
    <RowGroup>
      {[...together.actions]
        .reverse()
        .slice(0, 30)
        .map((action) => (
          <GroupRow
            key={action.id}
            face={<Face person={personOf(action.user_id)} size="xs" />}
            label={`${action.user_id === me ? "You" : action.name} ${saidOf(action)}`}
            line={action.text ? oneLine(action.text) : undefined}
            lines={1}
          />
        ))}
    </RowGroup>
  );
}

/** Writes in someone else's chat, and answers what its own computer asks. The owner's computer carries it all out. */
export function SharedBuildFoot({
  sessionId,
  ownerName,
  agentName,
  working,
  known,
  together,
  typed,
  act,
}: {
  sessionId: string;
  ownerName: string;
  agentName: string;
  working: boolean;
  /** Turns the chat already shows. */
  known: ReadonlySet<string>;
  together?: SharedBuildTogether;
  typed: (draft: string) => void;
  act: (does: SharedBuildDoes) => Promise<void>;
}) {
  const personOf = usePersonOf();
  const { doing, problem, run } = useDoing();
  const draft = `shared-build:${sessionId}`;
  const text = useAgents((state) => state.drafts[draft] ?? "");
  const { write } = useAgents.getState();
  const waiting = waitingMessages(together, known);
  const question = together?.questions[0];

  const send = (kind: "message" | "steer") => {
    const said = text.trim();
    if (!said || doing) return;
    write(draft, "");
    typed("");
    void run(kind, async () => {
      try {
        await act({ kind, text: said });
      } catch (reason) {
        write(draft, [said, useAgents.getState().drafts[draft]].filter(Boolean).join("\n\n"));
        throw reason;
      }
    });
  };
  const answer = (allows: boolean) =>
    question && void run("answer", () => act({ kind: "answer", question: question.id, allows }));

  return (
    <View className="gap-2">
      <TypingLine
        label={typingWords(
          (together?.people ?? [])
            .filter((person) => person.typing && person.user_id !== me)
            .map((person) => person.name),
        )}
      />
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      {waiting.length ? (
        <RowGroup>
          {waiting.map((action) => (
            <GroupRow
              key={action.id}
              face={<Face person={personOf(action.user_id)} size="xs" />}
              label={oneLine(action.text)}
              lines={1}
              line={`${action.kind === "steer" ? "Steering" : "Waiting"}, from ${action.user_id === me ? "you" : action.name}`}
              end={
                action.user_id === me && action.kind === "message" ? (
                  <IconButton
                    label="Take this message back"
                    icon={X}
                    disabled={Boolean(doing)}
                    onPress={() =>
                      void run(action.id, () => act({ kind: "unqueue", action: action.id }))
                    }
                  />
                ) : undefined
              }
            />
          ))}
        </RowGroup>
      ) : null}
      {question ? (
        <QuestionPanel
          title={question.summary || "Run a command in this chat’s computer"}
          actions={
            <>
              <Button
                size="lg"
                variant="quiet"
                label="Don’t allow"
                disabled={Boolean(doing)}
                onPress={() => answer(false)}
              />
              <Button
                size="lg"
                variant="primary"
                label="Allow once"
                busy={doing === "answer"}
                disabled={Boolean(doing)}
                onPress={() => answer(true)}
              />
            </>
          }
        >
          <ScrollView
            bounces={false}
            style={{ maxHeight: 160 }}
            className="rounded-lg bg-control-hover"
          >
            <Text selectable mono size="meta" className="p-3">
              {question.details || question.summary}
            </Text>
          </ScrollView>
        </QuestionPanel>
      ) : (
        <>
          {working && text.trim() ? (
            <Button
              variant="quiet"
              label="Steer now"
              className="self-end"
              disabled={Boolean(doing)}
              onPress={() => send("steer")}
            />
          ) : null}
          <MessageBox
            value={text}
            onChangeText={(next) => {
              write(draft, next);
              typed(next);
            }}
            prompt={
              working || waiting.length
                ? `Message ${agentName}. It runs when it is its turn`
                : `Message ${agentName} in ${ownerName}’s chat`
            }
            held={Boolean(doing)}
            onSend={() => send("message")}
            onStop={working ? () => void run("stop", () => act({ kind: "stop" })) : undefined}
          />
        </>
      )}
    </View>
  );
}
