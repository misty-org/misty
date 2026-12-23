import type { Presence } from "@misty/ui-native";

/** Someone in a Space. A Bot takes part as a person does, and belongs to one. */
export type Person = {
  id: string;
  name: string;
  presence: Presence;
  /** What they set as their status, or what a Bot does. */
  line?: string;
  /** Given for a Bot: whose it is. */
  ownerId?: string;
};

export type Space = { id: string; name: string; memberIds: string[] };

export type Chat = {
  id: string;
  spaceId: string;
  /** `direct` and `group` are Direct Messages. Like channels, they belong to one Space. */
  kind: "text" | "voice" | "direct" | "group";
  /** Empty for a direct chat, which is named after the people in it. */
  name: string;
  category?: string;
  topic?: string;
  memberIds: string[];
  unread: number;
  muted?: boolean;
  /** Who is in a voice channel right now, and who of them is speaking. */
  inVoice?: string[];
  speaking?: string[];
};

export type Reaction = { emoji: string; by: string[] };

export type Message = {
  id: string;
  chatId: string;
  authorId: string;
  /** When it was sent, in milliseconds. */
  at: number;
  text: string;
  replyTo?: string;
  /** The message whose thread this is in. It shows there and not in the channel. */
  threadOf?: string;
  reactions?: Reaction[];
  edited?: boolean;
  pinned?: boolean;
  /** A Bot's reply its owner hasn't approved. Nobody else sees it. */
  draft?: boolean;
};
