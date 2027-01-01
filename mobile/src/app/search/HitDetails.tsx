import {
  Button,
  ButtonPair,
  Icon,
  IconButton,
  Markdown,
  Notice,
  OptionRow,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import { goesOn } from "@misty/live/spaces/messageGroups";
import type { SpaceMessage } from "@misty/live/spaces/messageTypes";
import * as Clipboard from "expo-clipboard";
import { ArrowLeft, Check, Link } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { authorOf, Face } from "@/features/spaces/chats/Face";
import { shortTime } from "@/features/spaces/chats/time";
import { useAccount } from "@/state/accountStore";
import { messageLine, useChats } from "@/state/chatStore";
import { useLoaded } from "@/state/loaded";
import { server } from "@/state/server";
import { messageOf } from "@/state/spaceMessage";
import type { PhoneHit } from "./hits";

/** One thing the search found, before it is opened: what is known about it, or the messages around it. */
export function HitDetails({ hit, onBack }: { hit: PhoneHit; onBack: () => void }) {
  const [copied, setCopied] = useState(false);
  const { link } = hit;
  return (
    <View className="gap-3 pb-3">
      <View className="flex-row items-center gap-1 px-2">
        <IconButton label="Back to the results" icon={ArrowLeft} onPress={onBack} />
        <View className="w-8 items-center">{hit.mark}</View>
        <View className="min-w-0 flex-1 px-1">
          <Text weight="semibold" tone="bright" accessibilityRole="header">
            {hit.title}
          </Text>
          {hit.detail ? (
            <Text size="meta" tone="muted">
              {hit.detail}
            </Text>
          ) : null}
        </View>
      </View>
      {hit.message ? <Around spaceId={hit.message.spaceId} id={hit.message.id} /> : null}
      {hit.facts?.length ? (
        <View className="gap-2 px-4">
          {hit.facts.map(({ label, value }) => (
            <View
              key={label}
              accessible
              accessibilityLabel={`${label}, ${value}`}
              className="flex-row gap-3"
            >
              <Text size="meta" tone="muted" className="w-24">
                {label}
              </Text>
              <Text size="meta" className="min-w-0 flex-1">
                {value}
              </Text>
            </View>
          ))}
        </View>
      ) : null}
      {link ? (
        <OptionRow
          label={copied ? "Copied" : "Copy link"}
          line="It opens in Misty on a computer."
          mark={<Icon icon={copied ? Check : Link} color="cream-muted" />}
          onPress={() => void Clipboard.setStringAsync(link).then(() => setCopied(true))}
        />
      ) : null}
    </View>
  );
}

/** What stays under the details, with the way on last. */
export function HitButtons({
  opening,
  onBack,
  onOpen,
}: {
  opening: boolean;
  onBack: () => void;
  onOpen: () => void;
}) {
  return (
    <ButtonPair className="px-3 pt-3">
      <Button size="lg" variant="quiet" label="Back" onPress={onBack} />
      <Button
        size="lg"
        variant="primary"
        label={opening ? "Opening" : "Open"}
        disabled={opening}
        onPress={onOpen}
      />
    </ButtonPair>
  );
}

/** A message with a few before and after it, as it was said. */
function Around({ spaceId, id }: { spaceId: string; id: string }) {
  const people = useChats((state) => state.people);
  const blocked = useAccount((state) => state.blocked);
  const { answer, problem, reload } = useLoaded(`${spaceId} ${id}`, () =>
    server<{ messages?: SpaceMessage[] }>(
      `/spaces/${encodeURIComponent(spaceId)}/messages/${encodeURIComponent(id)}/around?each=8`,
    ),
  );
  if (problem)
    return (
      <Notice
        tone="error"
        message={`This conversation couldn't load. ${problem}`}
        action={{ label: "Try again", onPress: reload }}
        className="mx-3"
      />
    );
  if (!answer)
    return (
      <View className="items-center py-6">
        <Spinner label="Opening the conversation" />
      </View>
    );
  const hidden = new Set(blocked?.map((person) => person.id));
  const messages = (answer.messages ?? [])
    .filter((row) => !row.sender_user_id || !hidden.has(row.sender_user_id))
    .map(messageOf);
  return (
    <View className="px-2">
      {messages.map((message, index) => {
        const before = messages[index - 1];
        const follows = goesOn(before && { author: before.authorId, at: before.at }, {
          author: message.authorId,
          at: message.at,
          reply: Boolean(message.replyTo),
        });
        const author = authorOf(message, people);
        const words = message.text.trim();
        return (
          <View
            key={message.id}
            className={`flex-row gap-3 rounded-lg px-2 py-1 ${follows ? "" : "mt-2"} ${message.id === id ? "bg-row-active" : ""}`}
          >
            <View className="w-8 items-center">
              {follows ? null : <Face person={author} size="sm" />}
            </View>
            <View className="min-w-0 flex-1">
              {follows ? null : (
                <View className="flex-row items-baseline gap-2">
                  <Text weight="semibold" tone="bright">
                    {author.name}
                  </Text>
                  <Text size="caption" tone="muted">
                    {shortTime(message.at)}
                  </Text>
                </View>
              )}
              {words ? <Markdown text={words} /> : <Text tone="muted">{messageLine(message)}</Text>}
            </View>
          </View>
        );
      })}
    </View>
  );
}
