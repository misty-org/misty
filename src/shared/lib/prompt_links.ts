// Adapted from T3 Code packages/shared/src/{promptLinks,model}.ts, 3230a8a3.
// Copyright (c) 2026 T3 Tools Inc. MIT, see NOTICE.
const SLASH_COMMAND_PATTERN = /^\/[^\s/]+(?:\s|$)/u;

/**
 * Before further lines, the first line's indentation belongs to the code or outline they form, so
 * only leading blank lines go. A slash command only runs at the very start, so it is never indented.
 */
export function trimMessageText(text: string): string {
  const trimmed = text.replace(/^\s*\n/u, "").trimEnd();
  const body = trimmed.trimStart();
  return trimmed.includes("\n") && !SLASH_COMMAND_PATTERN.test(body) ? trimmed : body;
}

export const PROMPT_LINK_MAX_PROMPT_LENGTH = 8_000;

export interface PromptLinkRepository {
  /** Lower case, as repository keys spell it. */
  readonly host: string;
  /** The repository's path below the host, as written in the link: `owner/name`. */
  readonly path: string;
  /** The repository's browser URL, used for display only. */
  readonly url: string;
}

export interface PromptLinkPullRequest {
  readonly repository: PromptLinkRepository;
  readonly number: number;
  readonly url: string;
}

/**
 * Reads the full URLs a link names. Only the client knows every source control host, so it
 * supplies this; null when no host it knows serves the URL.
 */
export interface PromptLinkSourceControl {
  readonly repository: (url: string) => PromptLinkRepository | null;
  readonly pullRequest: (url: string) => PromptLinkPullRequest | null;
}

export interface LinkedPrompt {
  readonly text: string;
  readonly hiddenCharacters: number;
}

export type NewThreadLink =
  | {
      readonly kind: "new";
      readonly prompt: LinkedPrompt;
      readonly repository: PromptLinkRepository | null;
      readonly provider: string | null;
      readonly model: string | null;
    }
  | {
      readonly kind: "pull-request";
      readonly pullRequest: PromptLinkPullRequest;
      readonly prompt: LinkedPrompt | null;
    };

export type PromptLinkResult<T, E extends string = string> =
  { readonly ok: true; readonly value: T } | { readonly ok: false; readonly error: E };

// Hidden characters let models read instructions invisible to the person reviewing the prompt.
const HIDDEN_CHARACTERS =
  // eslint-disable-next-line no-control-regex, no-misleading-character-class -- Remove individual invisible controls and selectors even inside larger graphemes.
  /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F-\u009F\u00AD\u034F\u061C\u115F\u1160\u17B4\u17B5\u180B-\u180F\u200B\u200C\u200E\u200F\u202A-\u202E\u2060-\u206F\u3164\uFE00-\uFE0D\uFEFF\uFFA0\uFFF0-\uFFFB\u{1BCA0}-\u{1BCA3}\u{1D173}-\u{1D17A}\u{E0000}-\u{E0FFF}]/gu;
// Numeric emoji ranges because Hermes lacks Unicode property escapes.
const isEmojiPart = (codePoint: number | undefined) =>
  codePoint !== undefined &&
  ((codePoint >= 0x1f000 && codePoint <= 0x1faff) ||
    (codePoint >= 0x2190 && codePoint <= 0x2bff) ||
    codePoint === 0xfe0f);

export function sanitizeLinkedPrompt(raw: string): LinkedPrompt {
  let hiddenCharacters = 0;
  const visible = Array.from(
    raw.replace(/\r\n?|[\u2028\u2029]/g, "\n").replace(HIDDEN_CHARACTERS, () => {
      hiddenCharacters++;
      return "";
    }),
  );
  const text = visible
    .filter((character, index) => {
      if (character !== "\u200D") return true;
      const kept =
        isEmojiPart(visible[index - 1]?.codePointAt(0)) &&
        isEmojiPart(visible[index + 1]?.codePointAt(0));
      if (!kept) hiddenCharacters++;
      return kept;
    })
    .join("");
  return { text: trimMessageText(text), hiddenCharacters };
}

// `owner/name` and `owner/name/123` (or `#123`) are short for GitHub.
const SHORT_FORM_HOST = "github.com";
const OWNER = /^[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})$/;
const NAME = /^[A-Za-z0-9._-]{1,100}$/;

function shortFormRepositoryUrl(owner: string, name: string): string | null {
  const trimmedName = name.replace(/\.git$/i, "");
  return OWNER.test(owner) && NAME.test(trimmedName) && !/^\.+$/.test(trimmedName)
    ? `https://${SHORT_FORM_HOST}/${owner}/${trimmedName}`
    : null;
}

/** How a link names its repository to the person opening it: the host too, unless GitHub. */
export function promptLinkRepositoryName(repository: PromptLinkRepository): string {
  return repository.host === SHORT_FORM_HOST
    ? repository.path
    : `${repository.host}/${repository.path}`;
}

function readRepository(
  value: string,
  sourceControl: PromptLinkSourceControl,
): PromptLinkRepository | null {
  const trimmed = value.trim();
  const short = /^([^/\s:]+)\/([^/\s]+)$/.exec(trimmed);
  const url = short?.[1] && short[2] ? shortFormRepositoryUrl(short[1], short[2]) : trimmed;
  return url === null ? null : sourceControl.repository(url);
}

function readPullRequest(
  value: string,
  sourceControl: PromptLinkSourceControl,
): PromptLinkPullRequest | null {
  const trimmed = value.trim();
  const short = /^([^/\s#:]+)\/([^/\s#]+)(?:\/|#)(\d+)$/.exec(trimmed);
  if (!short?.[1] || !short[2] || !short[3]) return sourceControl.pullRequest(trimmed);
  const repositoryUrl = shortFormRepositoryUrl(short[1], short[2]);
  return repositoryUrl === null
    ? null
    : sourceControl.pullRequest(`${repositoryUrl}/pull/${short[3]}`);
}

export type PromptLinkError =
  | "prompt-too-long"
  | "prompt-only-hidden"
  | "unreadable-pull-request"
  | "missing-prompt"
  | "unreadable-repository";

function englishPromptLinkError(error: PromptLinkError): string {
  switch (error) {
    case "prompt-too-long":
      return `This prompt is longer than ${PROMPT_LINK_MAX_PROMPT_LENGTH.toLocaleString("en-US")} characters, so Misty did not open it.`;
    case "prompt-only-hidden":
      return "This prompt had only hidden characters, so it may be malicious. Misty did not open it.";
    case "unreadable-pull-request":
      return "This link names a pull request Misty cannot read.";
    case "missing-prompt":
      return "This link has no prompt.";
    case "unreadable-repository":
      return "This link names a repository Misty cannot read.";
  }
}

export function readPrompt(
  params: URLSearchParams,
): PromptLinkResult<LinkedPrompt | null, PromptLinkError> {
  const raw = params.get("prompt");
  if (raw === null) return { ok: true, value: null };
  if (raw.length > PROMPT_LINK_MAX_PROMPT_LENGTH) {
    return { ok: false, error: "prompt-too-long" };
  }
  const prompt = sanitizeLinkedPrompt(raw);
  if (prompt.text.length === 0 && prompt.hiddenCharacters > 0) {
    return { ok: false, error: "prompt-only-hidden" };
  }
  return { ok: true, value: prompt.text.length > 0 ? prompt : null };
}

const optionalParam = (params: URLSearchParams, key: string) => params.get(key)?.trim() || null;

export function parseNewThreadLink(
  search: string,
  sourceControl: PromptLinkSourceControl,
  describe: (error: PromptLinkError) => string = englishPromptLinkError,
): PromptLinkResult<NewThreadLink> {
  const params = new URLSearchParams(search);
  const prompt = readPrompt(params);
  if (!prompt.ok) return { ok: false, error: describe(prompt.error) };
  const pr = params.get("pr");
  if (pr !== null) {
    const pullRequest = readPullRequest(pr, sourceControl);
    if (pullRequest === null) {
      return { ok: false, error: describe("unreadable-pull-request") };
    }
    return { ok: true, value: { kind: "pull-request", pullRequest, prompt: prompt.value } };
  }
  if (prompt.value === null) return { ok: false, error: describe("missing-prompt") };
  const repo = params.get("repo");
  const repository = repo === null ? null : readRepository(repo, sourceControl);
  if (repo !== null && repository === null) {
    return { ok: false, error: describe("unreadable-repository") };
  }
  return {
    ok: true,
    value: {
      kind: "new",
      prompt: prompt.value,
      repository,
      provider: optionalParam(params, "provider")?.toLowerCase() ?? null,
      model: optionalParam(params, "model"),
    },
  };
}

// A link can name public forge metadata. It never supplies a checkout path,
// credentials, executable, environment, agent identifier or authorization.
function repository(raw: string): PromptLinkRepository | null {
  const match = /^https:\/\/(github\.com|gitlab\.com)\/([a-z0-9._/-]{1,400})\/?$/i.exec(raw);
  if (!match) return null;
  const host = match[1]!.toLowerCase();
  const path = match[2]!.replace(/\/$/, "").replace(/\.git$/i, "");
  const parts = path.split("/");
  if (parts.length < 2 || (host === "github.com" && parts.length !== 2)) return null;
  if (parts.some((part) => !NAME.test(part) || /^\.+$/.test(part) || part === "-")) return null;
  if (host === "github.com" && !OWNER.test(parts[0]!)) return null;
  return { host, path, url: "https://" + host + "/" + path };
}

// Adapted from T3 findPromptLinkProjects. Compare canonical forge identities
// locally, without resolving arbitrary hosts, credentials or file paths.
export function matchesPromptRepository(reference: PromptLinkRepository, remote?: string) {
  if (!remote || remote.length > 512) return false;
  const https = remote
    .trim()
    .replace(/^git@(github\.com|gitlab\.com):/i, "https://$1/")
    .replace(/^ssh:\/\/git@(github\.com|gitlab\.com)\//i, "https://$1/");
  const known = repository(https);
  return (
    known?.host === reference.host && known.path.toLowerCase() === reference.path.toLowerCase()
  );
}

const publicForges: PromptLinkSourceControl = {
  repository,
  pullRequest(raw) {
    const match = /^(https:\/\/[^?#]+?)(\/pull\/|\/-\/merge_requests\/)([1-9]\d{0,14})\/?$/.exec(
      raw,
    );
    if (!match) return null;
    const repo = repository(match[1]!);
    if (!repo || (repo.host === "github.com") !== (match[2] === "/pull/")) return null;
    return { repository: repo, number: Number(match[3]), url: repo.url + match[2] + match[3] };
  },
};

export function incomingPrompt(search: string): PromptLinkResult<NewThreadLink> {
  const invalid = { ok: false, error: "This prompt link is invalid." } as const;
  if (search.length > 110_000 || /%(?![\da-f]{2})/i.test(search)) return invalid;
  const query = new URLSearchParams(search);
  if (query.size > 5 || (query.has("pr") && query.has("repo"))) return invalid;
  for (const [key, value] of query) {
    if (
      !["prompt", "repo", "pr", "provider", "model"].includes(key) ||
      query.getAll(key).length > 1 ||
      value.includes("\ufffd")
    )
      return invalid;
    if ((key === "provider" || key === "model") && !/^[a-zA-Z0-9_./:-]{1,120}$/.test(value))
      return invalid;
  }
  return parseNewThreadLink(search, publicForges);
}

export function buildPromptLink(text: string) {
  const url = new URL("misty://new");
  url.searchParams.set("prompt", text);
  return url.toString();
}
