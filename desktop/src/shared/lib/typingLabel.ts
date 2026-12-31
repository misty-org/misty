export function typingLabel(named: string[]): string {
  if (named.length === 0) return "";
  if (named.length === 1) return `${named[0]} is typing…`;
  if (named.length === 2) return `${named[0]} and ${named[1]} are typing…`;
  return `${named[0]}, ${named[1]} and ${named.length - 2} others are typing…`;
}
