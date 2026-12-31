import type { MistyPickerSource } from "@/features/file-access";
import type { ChatComposerSuggestion } from "@/features/spaces/api/dto/spaceChat";
import type { ChatSuggestionsState } from "./useChatSuggestions";
import type { SpaceChatDraft } from "@/features/spaces/chat/composer/useSpaceChatDraft";
import { rememberEmoji } from "@/features/spaces/chat/emoji/emojiData";

const FILES_SHORTCUT = /(^|\s)@files\s*$/i;
const TIME_SHORTCUT = /(^|\s)@time\s$/i;
const LEADING_SLASH_COMMAND = /^\/([^\s/]*)$/;
const TRAILING_MENTION = /(?:^|\s)@([^\s@]*)$/;
const TRAILING_CHANNEL = /(?:^|\s)#([^\s#]*)$/;
const TRAILING_EMOJI = /(?:^|\s):([a-z0-9_+-]{2,})$/i;

export function useComposerInput(options: {
  draft: SpaceChatDraft;
  suggestions: ChatSuggestionsState;
  canWriteMessages: boolean;
  canUploadAttachments: boolean;
  openPicker: (source: MistyPickerSource) => void;
  onOpenTimestamp?: () => void;
  onSelectCommand?: (commandId: string, botName?: string) => boolean;
}) {
  const { draft, suggestions, canWriteMessages } = options;

  const onChange = (value: string) => {
    if (!canWriteMessages) return;
    if (FILES_SHORTCUT.test(value)) {
      draft.setText(value.replace(FILES_SHORTCUT, "$1"));
      suggestions.setOpen(false);
      if (options.canUploadAttachments && draft.attachmentSlotsLeft > 0)
        options.openPicker("files");
      return;
    }
    if (options.onOpenTimestamp && TIME_SHORTCUT.test(value)) {
      draft.setText(value.replace(TIME_SHORTCUT, "$1"));
      suggestions.setOpen(false);
      options.onOpenTimestamp();
      return;
    }
    draft.setText(value);
    const slashMatch = value.match(LEADING_SLASH_COMMAND);
    if (slashMatch) {
      suggestions.openAt(slashMatch[1], "/");
      return;
    }
    const mentionMatch = value.match(TRAILING_MENTION);
    if (mentionMatch) {
      suggestions.openAt(mentionMatch[1]);
      return;
    }
    const channelMatch = value.match(TRAILING_CHANNEL);
    if (channelMatch) {
      suggestions.openAt(channelMatch[1], "#");
      return;
    }
    const emojiMatch = value.match(TRAILING_EMOJI);
    if (emojiMatch) {
      suggestions.openAt(emojiMatch[1], ":");
      return;
    }
    suggestions.close();
  };

  const select = (suggestion: ChatComposerSuggestion) => {
    if (suggestion.kind === "command") {
      suggestions.close();
      if (options.onSelectCommand?.(suggestion.id, suggestion.botName)) {
        return;
      }
      if (suggestion.botName) {
        draft.setText(`@${suggestion.botName} `);
        return;
      }
      if (suggestion.id === "silent") {
        draft.setText("@silent ");
        return;
      }
      draft.setText(`/${suggestion.label} `);
      return;
    }
    if (suggestion.kind === "channel") {
      draft.setText((current) =>
        current.replace(/(^|\s)#[^\s#]*$/, `$1[#${suggestion.label}](${suggestion.url}) `),
      );
      suggestions.close();
      return;
    }
    if (suggestion.kind === "emoji") {
      rememberEmoji(suggestion.emoji);
      const inserted = suggestion.insertText ?? suggestion.emoji;
      draft.setText((current) => current.replace(/(^|\s):[a-z0-9_+-]{2,}$/i, `$1${inserted} `));
      suggestions.close();
      return;
    }
    draft.setText((current) => current.replace(/(^|\s)@[^\s@]*$/, `$1@${suggestion.label} `));
    suggestions.close();
  };

  const beginMention = () => {
    draft.setText((current) => `${current}${current && !current.endsWith(" ") ? " " : ""}@`);
    suggestions.openAt("");
  };

  return { onChange, select, beginMention };
}
