import { BottomSheet, ChatRow, Icon, NavRow, SearchField, SectionHeading, Spinner, Text } from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Hash } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { BotRow } from "@/bots/BotRow";
import { ChatFace, Face } from "@/chats/Face";
import { MessageResult } from "@/chats/MessageResult";
import { FileRow } from "@/library/FileRow";
import { chatName, isDirect, me, useChats } from "@/model/chat_store";
import { useBots } from "@/model/bot_store";
import { useLibrary } from "@/model/library_store";
import { isBotThread, useStore } from "@/model/store";
import { taskKey, useTasks } from "@/model/task_store";
import { FoundFiles } from "@/places/FoundFiles";
import { useFilesFound } from "@/places/use_files_found";
import type { PagesNavigation } from "@/shell/pages";
import { TaskItem } from "@/tasks/TaskItem";
import { ConversationRow } from "@/work/ConversationRow";

/** Finds work on every computer, tasks in every Space, the person's own files, and files, chats, people and messages in the open Space. */
export function SearchSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const [query, setQuery] = useState("");
  const conversations = useStore((state) => state.conversations);
  const bots = useBots((state) => state.bots);
  const tasks = useTasks((state) => state.tasks);
  const library = useLibrary((state) => state.files);
  const projects = useTasks((state) => state.projects);
  const { chats, people, messages, spaces, spaceId, direct } = useChats();
  const asked = query.trim().toLowerCase().replace(/^[#@]/, "");
  const has = (text: string) => Boolean(asked) && text.toLowerCase().includes(asked);

  const here = chats.filter((item) => item.spaceId === spaceId && item.kind !== "voice");
  const hereIds = new Set(here.map((item) => item.id));
  const members = spaces.find((item) => item.id === spaceId)?.memberIds ?? [];
  const work = conversations.filter((item) => !isBotThread(item) && has(item.title));
  const ownBots = bots.filter((item) => has(item.name));
  const todo = tasks.filter((item) => !item.archived && (has(item.title) || has(taskKey(item, projects))));
  const files = library.filter((item) => item.spaceId === spaceId && has(item.name));
  // One person is found under People, so only channels and groups are listed by name.
  const places = here.filter((item) => item.kind !== "direct" && has(chatName(item, people)));
  const persons = people.filter((item) => item.id !== me && !item.ownerId && members.includes(item.id) && has(item.name));
  const said = messages.filter((item) => hereIds.has(item.chatId) && has(item.text)).sort((a, b) => b.at - a.at).slice(0, 20);
  const own = useFilesFound(open ? asked : "");
  const looking = own.some((item) => !item.files);
  const nothing = !own.some((item) => item.files?.length) && !work.length && !ownBots.length && !todo.length && !files.length && !places.length && !persons.length && !said.length;

  const go = (act: () => void) => {
    onClose();
    act();
  };
  return (
    <BottomSheet full open={open} onClose={onClose} label="Search">
      <SearchField autoFocus label="Search work, tasks, files and chats" value={query} onChangeText={setQuery} className="mx-3 mb-2" />
      {work.length ? <SectionHeading title="Work" /> : null}
      {work.map((item) => (
        <ConversationRow key={item.id} conversation={item} onPress={() => go(() => navigation.navigate("Conversation", { id: item.id }))} />
      ))}
      {ownBots.length ? <SectionHeading title="Bots" /> : null}
      {ownBots.map((item) => (
        <BotRow key={item.botId} bot={item} onPress={() => go(() => navigation.navigate("Conversation", { id: item.sessionId }))} />
      ))}
      {todo.length ? <SectionHeading title="Tasks" /> : null}
      {todo.map((item) => (
        <TaskItem key={item.id} task={item} onPress={() => go(() => navigation.navigate("Task", { id: item.id }))} />
      ))}
      {files.length ? <SectionHeading title="Library" /> : null}
      {files.map((item) => (
        <FileRow key={item.id} file={item} onPress={() => go(() => navigation.navigate("File", { id: item.id }))} />
      ))}
      <FoundFiles found={own} words={asked} go={go} />
      {places.length ? <SectionHeading title="Channels and groups" /> : null}
      {places.map((item) => (
        <NavRow
          key={item.id}
          mark={isDirect(item) ? <ChatFace chat={item} people={people} size="sm" /> : <Icon icon={Hash} color="cream-muted" />}
          label={chatName(item, people)}
          unread={item.unread}
          onPress={() => go(() => navigation.navigate("Chat", { id: item.id }))}
        />
      ))}
      {persons.length ? <SectionHeading title="People" /> : null}
      {persons.map((person) => (
        <ChatRow
          key={person.id}
          face={<Face person={person} presence />}
          name={person.name}
          line={person.line}
          onPress={() => go(() => navigation.navigate("Chat", { id: direct([person.id]) }))}
        />
      ))}
      {said.length ? <SectionHeading title="Messages" /> : null}
      {said.map((message) => {
        const chat = here.find((item) => item.id === message.chatId)!;
        return (
          <MessageResult
            key={message.id}
            message={message}
            place={isDirect(chat) ? undefined : `#${chat.name}`}
            onPress={() =>
              go(() =>
                message.threadOf
                  ? navigation.navigate("Thread", { id: message.threadOf, messageId: message.id })
                  : navigation.navigate("Chat", { id: chat.id, messageId: message.id }),
              )
            }
          />
        );
      })}
      {open && asked && nothing ? (
        <View className="items-center px-6 pt-8">
          {looking ? <Spinner label="Looking through your files" /> : <Text tone="muted">Nothing matches “{query.trim()}”</Text>}
        </View>
      ) : null}
    </BottomSheet>
  );
}
