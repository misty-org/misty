export function projectRemote(url: string) {
  const match =
    /^(?:(?:https:\/\/|ssh:\/\/git@)(github\.com|gitlab\.com)\/|git@(github\.com|gitlab\.com):)([a-zA-Z0-9_./-]+)$/.exec(
      url,
    );
  if (!match) return;
  const host = match[1] || match[2];
  const path = match[3].replace(/\.git$/, "");
  const parts = path.split("/");
  const key = host + "/" + path;
  if (
    key.length > 255 ||
    path.includes("..") ||
    path.endsWith(".git") ||
    parts.length < 2 ||
    (host === "github.com" && parts.length !== 2) ||
    parts.some(
      (part) => !part || /^[.-]/.test(part) || part.endsWith(".") || part.endsWith(".lock"),
    )
  )
    return;
  return {
    key,
    web: "https://" + key,
    leaf: parts.at(-1),
    host: host === "github.com" ? "GitHub" : "GitLab",
  };
}
