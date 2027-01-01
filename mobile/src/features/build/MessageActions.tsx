import {
  buildPromptLink,
  PROMPT_LINK_MAX_PROMPT_LENGTH,
} from "@misty/agent-kit/conversation/promptLink";
import { replyDetails } from "@misty/agent-kit/conversation/replyDetails";
import { ActionSheet, IconButton, Press, Text } from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy, GitFork, Link2, RefreshCw, Reply } from "lucide-react-native";
import { useState, type ReactNode } from "react";
import { View } from "react-native";
import { clock, isSameDay } from "@/features/spaces/chats/time";
import type { TurnReading } from "@/state/turnReading";

const copy = (text: string) => void Clipboard.setStringAsync(text);
const stamp = (at: number) =>
  isSameDay(at, Date.now())
    ? clock(at)
    : new Date(at).toLocaleString(undefined, {
        month: "short",
        day: "numeric",
        hour: "numeric",
        minute: "2-digit",
      });

/** What can be done with a message the person sent. Holding it opens them. */
export function MessageActions({
  text,
  onQuote,
  onAgain,
  children,
}: {
  text: string;
  onQuote?: (text: string) => void;
  onAgain?: () => void;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(false);

  return (
    <>
      <Press
        scrolls
        wash="bg-control-active rounded-xl"
        accessibilityHint="Hold for more"
        accessibilityActions={[{ name: "activate" }]}
        onAccessibilityAction={() => setOpen(true)}
        onLongPress={() => setOpen(true)}
      >
        {children}
      </Press>
      <ActionSheet
        open={open}
        onClose={() => setOpen(false)}
        label="Message actions"
        rows={[
          ...(onQuote ? [{ label: "Reply", icon: Reply, onPress: () => onQuote(text) }] : []),
          { label: "Copy text", icon: Copy, onPress: () => copy(text) },
          ...(text.length <= PROMPT_LINK_MAX_PROMPT_LENGTH
            ? [
                {
                  label: "Copy prompt link",
                  icon: Link2,
                  onPress: () => copy(buildPromptLink(text)),
                },
              ]
            : []),
          ...(onAgain ? [{ label: "Ask again", icon: RefreshCw, onPress: onAgain }] : []),
        ]}
      />
    </>
  );
}

/** Under a finished reply: when it came, what it took, and what can be done with it. */
export function ReplyFoot({
  reading,
  onQuote,
  onFork,
}: {
  reading: TurnReading;
  onQuote?: (text: string) => void;
  onFork?: () => void;
}) {
  const { answer, at, reply } = reading;
  const details = [at ? stamp(at) : "", reply ? replyDetails(reply, "") : ""]
    .filter(Boolean)
    .join(", ");
  return (
    <View className="-my-2 -ml-2 flex-row items-center">
      <IconButton label="Copy reply" icon={Copy} onPress={() => copy(answer)} />
      {onQuote ? (
        <IconButton label="Reply to this" icon={Reply} onPress={() => onQuote(answer)} />
      ) : null}
      {onFork ? <IconButton label="Fork conversation" icon={GitFork} onPress={onFork} /> : null}
      {details ? (
        <Text size="caption" tone="muted" className="shrink pl-1 tabular-nums">
          {details}
        </Text>
      ) : null}
    </View>
  );
}
