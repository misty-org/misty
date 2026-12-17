// Adapted from T3 Code apps/server/src/provider/userInputAttachments.ts and
// apps/web/src/questionAttachments.ts (3230a8a3, MIT © 2026 T3 Tools Inc.).
// Keep the CLI's answer shape. Use only the reviewed text, without granting
// the provider access to a path or putting a file in the channel's draft.
import { containsReviewCredential } from "@/features/agents/conversations/composer/review_credentials";
import { maxMistyImageBytes } from "@/features/agents/conversations/composer/misty_image_values";
import { pickFile } from "@/shared/lib/file_pick";

export type QuestionFile = { name: string; text: string };
const extensions = [".txt", ".md", ".csv", ".json", ".docx", ".pdf"];
const maxAnswerBytes = 64 * 1024;

export async function pickQuestionFile(
  verify: () => void,
  pasted?: File,
): Promise<QuestionFile | undefined> {
  verify();
  const file =
    pasted ?? (await pickFile({ title: "Attach document to answer", accept: extensions }));
  if (!file) return;
  verify();
  const extension = file.name.slice(file.name.lastIndexOf(".")).toLowerCase();
  if (!extensions.includes(extension))
    throw new Error("Choose a TXT, Markdown, CSV, JSON, PDF or Word (.docx) file.");
  if (containsReviewCredential(file.name))
    throw Error("Remove credentials from the file name before attaching it.");
  const isPdf = extension === ".pdf";
  const isWord = extension === ".docx";
  if (file.size > (isWord || isPdf ? maxMistyImageBytes : maxAnswerBytes))
    throw new Error("This document is too large. Attach a smaller section.");
  const bytes = await file.arrayBuffer();
  verify();
  let text: string;
  if (isPdf) {
    if (!new TextDecoder().decode(bytes.slice(0, 5)).startsWith("%PDF-"))
      throw Error("Choose a valid text PDF.");
    const { questionPdfText } = await import("./question_pdf");
    text = await questionPdfText(bytes, maxAnswerBytes, verify);
  } else if (isWord) {
    const { extractMistyDocumentText } =
      await import("@/features/agents/conversations/composer/misty_document_text");
    text = await extractMistyDocumentText(bytes);
  } else {
    try {
      text = new TextDecoder("utf-8", { fatal: true }).decode(bytes);
    } catch {
      throw new Error("Save this document as UTF-8 text and attach it again.");
    }
  }
  if (!text.trim() || text.includes("\0"))
    throw new Error("This document has no readable text. Choose a different file.");
  if (new TextEncoder().encode(text).length > maxAnswerBytes)
    throw new Error("This document has more than 64 KiB of text. Attach a smaller section.");
  verify();
  if (containsReviewCredential(text))
    throw Error("Remove credentials from this document before attaching it.");
  return { name: file.name, text };
}

export function withQuestionFiles(
  answer: string | string[] | null,
  files: readonly QuestionFile[] | undefined,
) {
  if (!files?.length) return answer;
  const text = files
    .map((file) => `Attached file ${JSON.stringify(file.name)}\n${JSON.stringify(file.text)}`)
    .join("\n");
  return Array.isArray(answer) ? [...answer, text] : answer ? `${answer}\n\n${text}` : text;
}

export function questionAnswerTooLarge(answers: Record<string, string | string[]>) {
  return new TextEncoder().encode(JSON.stringify(answers)).length > maxAnswerBytes;
}
