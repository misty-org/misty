import {
  Bold,
  Code,
  Eye,
  EyeOff,
  FileCode2,
  Italic,
  Link2,
  Quote,
  Strikethrough,
  Underline,
  X,
} from "lucide-react";
import {
  Button,
  FormatBar,
  FormatBarGap,
  FormatButton,
  IconButton,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { FormattedMessageContent } from "@/features/spaces/chat/components/ChatMessageParts";

export function ComposerFormatBar(props: {
  onWrap(before: string, after?: string, placeholder?: string): void;
  onPrefixLines(prefix: string): void;
}) {
  return (
    <div className="mb-1.5 flex justify-start px-1">
      <FormatBar label="Format text">
        <FormatButton label="Bold" shortcut="⌘B" onPress={() => props.onWrap("**")}>
          <Bold />
        </FormatButton>
        <FormatButton label="Italic" shortcut="⌘I" onPress={() => props.onWrap("*")}>
          <Italic />
        </FormatButton>
        <FormatButton label="Underline" shortcut="⌘U" onPress={() => props.onWrap("__")}>
          <Underline />
        </FormatButton>
        <FormatButton label="Strikethrough" onPress={() => props.onWrap("~~")}>
          <Strikethrough />
        </FormatButton>
        <FormatBarGap />
        <FormatButton label="Inline code" shortcut="⌘E" onPress={() => props.onWrap("`")}>
          <Code />
        </FormatButton>
        <FormatButton label="Code block" onPress={() => props.onWrap("```\n", "\n```", "code")}>
          <FileCode2 />
        </FormatButton>
        <FormatButton label="Spoiler" onPress={() => props.onWrap("||")}>
          <EyeOff />
        </FormatButton>
        <FormatButton label="Quote" onPress={() => props.onPrefixLines("> ")}>
          <Quote />
        </FormatButton>
        <FormatButton label="Link" onPress={() => props.onWrap("[", "](https://)", "link text")}>
          <Link2 />
        </FormatButton>
      </FormatBar>
    </div>
  );
}

export function ComposerFormattingPreview(props: {
  spaceId: string;
  text: string;
  dismissed: boolean;
  onDismissedChange(next: boolean): void;
}) {
  return (
    <div className="mb-1.5 px-1">
      {props.dismissed ? (
        <Button
          type="button"
          variant="quiet"
          icon={Eye}
          onClick={() => props.onDismissedChange(false)}
        >
          Show formatting preview
        </Button>
      ) : (
        <Surface
          tone="card"
          radius="md"
          className="flex flex-col gap-1 border border-edge-faint px-3 py-2"
        >
          <div className="flex items-center justify-between gap-2">
            <Text size="caption" weight="medium" tone="muted">
              Formatting preview
            </Text>
            <IconButton
              label="Hide formatting preview"
              onClick={() => props.onDismissedChange(true)}
            >
              <X />
            </IconButton>
          </div>
          <div className="max-h-40 overflow-y-auto text-body">
            <FormattedMessageContent
              spans={[{ type: "text", text: props.text }]}
              spaceId={props.spaceId}
            />
          </div>
        </Surface>
      )}
    </div>
  );
}
