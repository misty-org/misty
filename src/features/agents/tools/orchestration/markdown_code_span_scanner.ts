// Ported from Orca src/shared/markdown/markdown-code-span-scanner.ts (MIT, Lovecast Inc.).
export function skipMarkdownBacktickRun(content: string, index: number): number {
  let end = index;
  while (content[end] === "`") {
    end += 1;
  }
  return end;
}
