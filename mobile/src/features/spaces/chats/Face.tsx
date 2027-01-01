import { BotIcon, FaceStack, PresenceFace } from "@misty-ui/mobile";
import { View } from "react-native";
import { me, othersIn } from "@/state/chatStore";
import type { Chat, Message, Person } from "@/state/chatTypes";
import { usePicture } from "@/state/peoplePictures";
import { PersonAvatar } from "./PersonAvatar";

const widths = { xs: 22.5, sm: 31.5, md: 40.5, lg: 45, xl: 81 } as const;
export type FaceSize = keyof typeof widths;

/** Someone's face, a Bot's as its own character. `presence` puts how they are on its corner. */
export function Face({
  person,
  size = "md",
  presence,
}: {
  person: Person;
  size?: FaceSize;
  presence?: boolean;
}) {
  const width = widths[size];
  const picture = usePicture(person.id, person.picture);
  const face = person.ownerId ? (
    <View
      style={{ width, height: width }}
      className="items-center justify-center rounded-full bg-control-hover"
    >
      <BotIcon
        seed={person.id}
        size={width * 0.72}
        state={person.presence === "working" ? "working" : "idle"}
      />
    </View>
  ) : (
    <PersonAvatar
      id={person.id}
      name={person.name}
      size={size}
      picture={picture}
      outline={person.outline}
      portrait={person.portrait}
    />
  );
  return presence ? (
    <PresenceFace presence={person.presence} size={width}>
      {face}
    </PresenceFace>
  ) : (
    face
  );
}

/** A direct chat's face: the other person's, or two of a group's. */
export function ChatFace({
  chat,
  people,
  size = "md",
}: {
  chat: Chat;
  people: Person[];
  size?: "sm" | "md";
}) {
  const others = othersIn(chat, people);
  if (others.length === 1) return <Face person={others[0]!} size={size} presence />;
  const width = widths[size];
  return (
    <View style={{ width, height: width }}>
      {others.slice(0, 2).map((person, index) => (
        <View
          key={person.id}
          className="absolute rounded-full border-[1.5px] border-charcoal-bg"
          style={index ? { right: -1.5, bottom: -1.5 } : { left: -1.5, top: -1.5 }}
        >
          <Face person={person} size="xs" />
        </View>
      ))}
    </View>
  );
}

/** Small overlapping faces, such as who is in a voice channel. */
export function Faces({
  people,
  speaking = [],
  label,
  size = "xs",
}: {
  people: Person[];
  speaking?: string[];
  label: string;
  size?: FaceSize;
}) {
  return (
    <FaceStack
      label={label}
      faces={people.map((person) => ({
        id: person.id,
        face: <Face person={person} size={size} />,
        speaking: speaking.includes(person.id),
      }))}
    />
  );
}

/** Whose Bot it is, or what a person says about themselves. */
export function aboutPerson(person: Person, people: Person[]) {
  if (!person.ownerId) return [person.emoji, person.line].filter(Boolean).join(" ") || undefined;
  const owner =
    person.ownerId === me
      ? "Your Bot"
      : `${people.find((item) => item.id === person.ownerId)?.name}'s Bot`;
  return person.line ? `${owner} · ${person.line}` : owner;
}

/** Who wrote a message. Someone who has left is still named as they were. */
export const authorOf = (
  message: Pick<Message, "authorId" | "authorName">,
  people: Person[],
): Person =>
  people.find((person) => person.id === message.authorId) ?? {
    id: message.authorId,
    name: message.authorName,
    presence: "offline",
  };
