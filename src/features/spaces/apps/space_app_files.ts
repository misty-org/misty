
export function acceptsFile(accept: readonly string[], mime: string, name: string): boolean {
  if (!accept.length) return true;
  const lower = name.toLowerCase();
  return accept.some((kind) =>
    kind.endsWith("/*")
      ? mime.startsWith(kind.slice(0, -1))
      : kind.startsWith(".")
        ? lower.endsWith(kind.toLowerCase())
        : mime === kind,
  );
}
