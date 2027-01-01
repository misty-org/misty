import type { MistyImageAttachment } from "@misty/agent-kit/conversation/conversationTypes";

type TextFile = Pick<MistyImageAttachment, "name" | "mimeType" | "previewUrl">;

/** A long paste that waits in a message box as a file. The names are the ones `composerPaste` gives. */
export function isPastedText(file: unknown): file is TextFile {
  const { name, mimeType, previewUrl } = (file ?? {}) as Partial<TextFile>;
  return (
    /^pasted-text(-\d+)?\.txt$/i.test(name ?? "") &&
    Boolean(mimeType?.startsWith("text/plain")) &&
    Boolean(previewUrl?.startsWith("data:"))
  );
}

/** What was pasted, in full. */
export function pastedText({ previewUrl }: Pick<TextFile, "previewUrl">): string {
  // The page's own network rules don't let it fetch a data: address.
  const content = atob(previewUrl.slice(previewUrl.indexOf(",") + 1));
  return new TextDecoder().decode(Uint8Array.from(content, (char) => char.charCodeAt(0)));
}
