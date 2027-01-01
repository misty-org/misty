import type { Presence } from "@misty-ui/mobile";

/** Someone in a Space. A Bot takes part as a person does, and belongs to one. */
export type Person = {
  id: string;
  name: string;
  presence: Presence;
  /** What they set as their status, or what a Bot does. */
  line?: string;
  /** The emoji beside their status. */
  emoji?: string;
  /** Which picture of theirs is the latest. Left out without one. */
  picture?: number;
  /** The color around their picture, as `#rrggbb`. */
  outline?: string;
  /** Which drawn face the Space gave them, for someone without a picture. */
  portrait?: number;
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
  topic?: string;
  memberIds: string[];
  unread: number;
  muted?: boolean;
};

type Reaction = { emoji: string; count: number; mine: boolean };

/** A file that went with a message. */
export type MessageFile = {
  id: string;
  name: string;
  mime: string;
  /** Zero where the server doesn't say. */
  size: number;
  /** Where it is on this phone. Left out until it is fetched. */
  uri?: string;
};

/** A file of the Space's Library that a message points to. */
type MessageLibraryFile = { id: string; name: string; size: number };

export type Message = {
  id: string;
  spaceId: string;
  chatId: string;
  /** Its place in the Space's messages. */
  seq: number;
  authorId: string;
  /** What they were called then, for someone who has left. */
  authorName: string;
  /** What its writer says they have started on, for a message that says only that. */
  claim?: string;
  /** Said by Misty and not by a person, such as who joined. */
  bySystem?: boolean;
  /** When it was sent, in milliseconds. */
  at: number;
  text: string;
  /** Who and which roles it names. Words for a whole channel, such as "everyone", have no ID. */
  mentions: { id?: string; name: string }[];
  replyTo?: string;
  /** The message whose thread this is in. It shows there and not in the channel. */
  threadOf?: string;
  /** How many answers its own thread has. */
  replies: number;
  reactions: Reaction[];
  edited?: boolean;
  attachments: MessageFile[];
  library: MessageLibraryFile[];
  /** Set until the server has it. */
  sending?: "sending" | "failed";
};

/** Every Space has one channel that isn't one of its conversations. This is its ID here. */
export const defaultChatId = (spaceId: string) => `${spaceId}:general`;
