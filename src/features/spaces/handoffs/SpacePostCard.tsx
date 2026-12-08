import { Check, Forward, Hammer } from "lucide-react";
import { useUserStore } from "@/features/account/core";
import { Surface, Text } from "@misty/ui";
import type { SpaceMessage } from "@/features/spaces/api/dto/entities";
import { useHandledHandoffs } from "./handled_handoffs";
import { HandoffActions } from "./HandoffActions";
import { handoffIsFor, incomingHandoffs, type SpacePost } from "./space_posts";

const cardClass = "mt-1 grid max-w-2xl gap-2 px-4 py-3";

export function SpacePostCard(props: {
  message: SpaceMessage;
  post: SpacePost;
  spaceId: string;
  onError: (message: string) => void;
}) {
  const { message, post } = props;
  const me = useUserStore((state) => state.me?.id ?? "");
  const handled = useHandledHandoffs(me, props.spaceId);
  if (post.kind === "claim")
    return (
      <Surface tone="faint" radius="xl" className={cardClass}>
        <Text bare size="meta" tone="muted" weight="medium" className="flex items-center gap-1.5">
          <Hammer aria-hidden="true" />
          Working on
        </Text>
        <Text as="p" size="body" tone="default" wrap className="m-0">
          {post.text}
        </Text>
      </Surface>
    );
  const forMe = handoffIsFor(message, me);
  const text = forMe ? (incomingHandoffs([message], me)[0]?.text ?? post.text) : post.text;
  return (
    <Surface tone="faint" radius="xl" className={cardClass}>
      <Text bare size="meta" tone="muted" weight="medium" className="flex items-center gap-1.5">
        <Forward aria-hidden="true" />
        Handoff
      </Text>
      <Text as="p" size="body" tone="default" wrap className="m-0 whitespace-pre-wrap">
        {text}
      </Text>
      {!forMe ? null : handled.includes(message.id) ? (
        <Text bare size="meta" tone="muted" className="flex items-center gap-1.5">
          <Check aria-hidden="true" />
          Answered
        </Text>
      ) : (
        <HandoffActions
          spaceId={props.spaceId}
          me={me}
          handoffId={message.id}
          text={text}
          agentId={
            message.content.find(
              (span): span is Extract<typeof span, { agent_id: string }> => "agent_id" in span,
            )?.agent_id
          }
          onError={props.onError}
        />
      )}
    </Surface>
  );
}
