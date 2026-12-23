export function skipMarkdownBacktickRun(content: string, index: number): number {
  let end = index;
  while (content[end] === "`") {
    end += 1;
  }
  return end;
}
