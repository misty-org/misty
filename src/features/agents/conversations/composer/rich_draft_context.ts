// Misty keeps its lightweight tokenizer and reference chips (`context_references.ts`)
// instead of adopting Lexical to keep startup fast, bundle size small, and the
// existing MIME, credential, and undo checks simple.

export const MAX_CONTEXT_CHIPS = 8;
