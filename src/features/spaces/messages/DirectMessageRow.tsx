import { useState } from "react";
import { Paperclip, Reply, SmilePlus } from "lucide-react";
import {
  AddReactionButton,
  Button,
  ChannelDivider,
  ChannelMessage,
  ChannelMessageText,
  ChannelReactions,
  IconButton,
  isOutgoingConversationMessage,
  ReactionChip,
  Text,
  notify,
} from "@misty/ui";
import { ChatEmojiPicker } from "@/features/spaces/chat/emoji/ChatEmojiPicker";
import { ChatAvatar } from "@/features/spaces/chat/components/ChatAvatar";
import { useMemberPicture } from "@/features/spaces/members/member_pictures";
import { downloadProtectedFile } from "@/features/spaces/api/protected_download";
import { directPath, socialAPI, type Direct, type ChatPost } from "./social_api";
import { canGroupPost, directReply, type DirectReply } from "./direct_reply";

const failed = () =>
  notify({ message: "That didn’t go through. Check your access and try again.", tone: "error" });
const dayLabel = new Intl.DateTimeFormat(undefined, {
  day: "numeric",
  month: "short",
  year: "numeric",
});
const formatter = new Intl.DateTimeFormat(undefined, {
  hour: "numeric",
  minute: "2-digit",
  month: "short",
  day: "numeric",
});

const shortClock = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });
export function DirectMessageRow({
  previous,
  unread,
  onReply,
  dm,
  post,
  me,
  refresh,
}: {
  previous?: ChatPost;
  unread: boolean;
  onReply?: (reply: DirectReply) => void;
  dm: Direct;
  post: ChatPost;
  me: string;
  refresh: () => void;
}) {
  const person = dm.members.find((p) => p.user_id === post.sender_user_id);
  const url = useMemberPicture(person?.user_id ?? "", person?.avatar_version ?? 0);
  const name = person?.username ?? "Former member";
  const [adding, setAdding] = useState(false);
  const [pending, setPending] = useState(false);
  const emoji = [...new Set((post.reactions ?? []).map((r) => r.emoji))];
  async function toggle(value: string) {
    if (pending) return;
    setPending(true);
    try {
      await socialAPI.react(
        dm.id,
        post.id,
        value,
        !!post.reactions?.some((r) => r.user_id === me && r.emoji === value),
      );
      setAdding(false);
      refresh();
    } catch {
      failed();
    } finally {
      setPending(false);
    }
  }
  const shownDate = new Date(post.created_at);
  const newDay =
    !previous || new Date(previous.created_at).toDateString() !== shownDate.toDateString();
  const outgoing = isOutgoingConversationMessage(
    { role: "human", userId: post.sender_user_id },
    me,
  );
  return (
    <>
      {newDay || unread ? (
        <div className="px-4">
          <ChannelDivider
            label={newDay ? dayLabel.format(shownDate) : undefined}
            kind={unread ? "new" : "date"}
          />
        </div>
      ) : null}
      <ChannelMessage
        outgoing={outgoing}
        avatar={
          <ChatAvatar id={post.sender_user_id} name={name} size="lg" src={url ?? undefined} />
        }
        name={name}
        time={shortClock.format(shownDate)}
        timeFull={formatter.format(shownDate)}
        dateTime={post.created_at}
        grouped={!unread && canGroupPost(post, previous)}
        active={adding}
        tools={
          <>
            <ChatEmojiPicker
              side="bottom"
              align="end"
              open={adding}
              onOpenChange={setAdding}
              onSelect={(emoji) => void toggle(emoji)}
            >
              <IconButton label="React" disabled={pending} aria-pressed={adding}>
                <SmilePlus />
              </IconButton>
            </ChatEmojiPicker>
            {onReply ? (
              <IconButton label="Quote reply" onClick={() => onReply(directReply(name, post))}>
                <Reply />
              </IconButton>
            ) : null}
          </>
        }
        after={
          post.attachments?.length || emoji.length ? (
            <>
              {post.attachments?.map((file) => (
                <Button
                  key={file.id}
                  variant="secondary"
                  className="max-w-full"
                  aria-label={"Download " + file.name}
                  onClick={() =>
                    void downloadProtectedFile(
                      directPath(dm.id) + "/attachments/" + encodeURIComponent(file.id),
                      file.name,
                      { cache: "no-store" },
                    ).catch(failed)
                  }
                >
                  <Paperclip />
                  <Text full className="min-w-0">
                    {file.name}
                  </Text>
                </Button>
              ))}
              {emoji.length ? (
                <ChannelReactions
                  add={
                    <ChatEmojiPicker
                      side="right"
                      align="start"
                      onSelect={(val) => void toggle(val)}
                    >
                      <AddReactionButton />
                    </ChatEmojiPicker>
                  }
                >
                  {emoji.map((value) => (
                    <ReactionChip
                      key={value}
                      emoji={value}
                      count={post.reactions?.filter((r) => r.emoji === value).length ?? 0}
                      mine={post.reactions?.some((r) => r.user_id === me && r.emoji === value)}
                      disabled={pending}
                      onToggle={() => void toggle(value)}
                    />
                  ))}
                </ChannelReactions>
              ) : null}
            </>
          ) : undefined
        }
      >
        <ChannelMessageText>{post.body}</ChannelMessageText>
      </ChannelMessage>
    </>
  );
}
