import { useEffect, useState } from "react";
import {
  Button,
  Input,
  OptionSelect,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  KNOWN_REVIEW_BOTS,
  repositoryFixes,
  setRepositoryFixes,
  type CommitAuthor,
  type MergeMethod,
  type RepositoryFixes,
  type RepositoryTarget,
} from "@misty/agent-kit/build/fixes";
import { methodName } from "./pullWords";
import { tellFailure, useReviewAction, useReviewRead } from "./useReview";

type Change = Parameters<typeof setRepositoryFixes>[1];

const EMAIL = /^[^\s@<>]+@[^\s@<>]+$/;

/** What applies to every chat in one repository: how new pull requests start, whose comments count, and who commits. */
export function RepositoryFixesSection({
  where,
  host,
  name,
}: {
  where: RepositoryTarget & { checkout?: string };
  host: string | null;
  name: string;
}) {
  const { data, error, put, refresh } = useReviewRead<RepositoryFixes>(
    "fixes",
    `repository ${host} ${JSON.stringify(where)}`,
    () => repositoryFixes(where, host),
    { host },
  );
  const { busy, run } = useReviewAction();
  const [bot, setBot] = useState("");
  if (!data)
    return error ? (
      <Text size="meta" tone="danger" wrap>
        {error}
      </Text>
    ) : null;

  const save = async (change: Change, said?: string) => {
    const before = Object.fromEntries(
      Object.keys(change).map((key) => [key, data[key as keyof Change]]),
    ) as Change;
    const next = await run(() => setRepositoryFixes(where, change, host));
    if (!next) {
      void refresh();
      return;
    }
    put(next);
    if (said)
      notify({
        message: said,
        action: {
          label: "Undo",
          onSelect: () => void setRepositoryFixes(where, before, host).then(put).catch(tellFailure),
        },
      });
  };
  const known = new Set<string>(KNOWN_REVIEW_BOTS.map(({ login }) => login));
  const bots = [
    ...KNOWN_REVIEW_BOTS,
    ...data.bots.filter((login) => !known.has(login)).map((login) => ({ login, name: login })),
  ];
  const chooseBot = (login: string, on: boolean) =>
    save({ bots: on ? [...data.bots, login] : data.bots.filter((other) => other !== login) });
  const addBot = () => {
    const login = bot
      .trim()
      .toLowerCase()
      .replace(/\[bot\]$/, "");
    if (!login) return;
    setBot("");
    if (!data.bots.includes(login)) void chooseBot(login, true);
  };

  return (
    <>
      <SettingsSection
        title={`New pull requests in ${name}`}
        description="For the pull requests you open yourself from a chat. Each can be changed on its own."
      >
        <SettingsRow
          label="Auto-fix"
          description="Lets Misty push fixes to the pull request’s own branch, never to the main one"
        >
          <Switch
            aria-label="Auto-fix new pull requests"
            checked={data.auto_fix}
            disabled={busy}
            onCheckedChange={(auto_fix) => void save({ auto_fix })}
          />
        </SettingsRow>
        <SettingsRow label="Auto-merge">
          <Switch
            aria-label="Auto-merge new pull requests"
            checked={data.auto_merge}
            disabled={busy}
            onCheckedChange={(auto_merge) => void save({ auto_merge })}
          />
        </SettingsRow>
        <SettingsRow label="How to merge">
          <OptionSelect
            aria-label="How to merge new pull requests"
            value={data.method ?? ""}
            disabled={busy}
            onValueChange={(method) =>
              void save({ method: method ? (method as MergeMethod) : null })
            }
            options={[
              { value: "", label: "The repository’s own way" },
              ...Object.entries(methodName).map(([value, label]) => ({ value, label })),
            ]}
          />
        </SettingsRow>
      </SettingsSection>
      <SettingsSection
        title="Review bots auto-fix may listen to"
        description="People with write access always count. Anyone else’s comments are left for you."
      >
        {bots.map(({ login, name: title }) => (
          <SettingsRow key={login} label={title} description={title === login ? undefined : login}>
            <Switch
              aria-label={title}
              checked={data.bots.includes(login)}
              disabled={busy}
              onCheckedChange={(on) => void chooseBot(login, on)}
            />
          </SettingsRow>
        ))}
        <SettingsRow label="Another bot">
          <Input
            aria-label="The bot’s name on GitHub"
            placeholder="Its name on GitHub"
            spellCheck={false}
            autoCapitalize="off"
            value={bot}
            onChange={(event) => setBot(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.nativeEvent.isComposing) addBot();
            }}
          />
          <Button size="sm" disabled={busy || !bot.trim()} onClick={addBot}>
            Add
          </Button>
        </SettingsRow>
      </SettingsSection>
      <Author data={data} busy={busy} save={save} />
    </>
  );
}

/** Who Misty's commits in this repository are by. Git in Terminal keeps its own name. */
function Author({
  data,
  busy,
  save,
}: {
  data: RepositoryFixes;
  busy: boolean;
  save(change: Change, said?: string): Promise<void>;
}) {
  const { author, own } = data;
  const [open, setOpen] = useState(Boolean(author));
  const [name, setName] = useState(author?.name ?? "");
  const [email, setEmail] = useState(author?.email ?? "");
  const savedName = author?.name ?? "";
  const savedEmail = author?.email ?? "";
  useEffect(() => {
    setOpen(Boolean(savedName || savedEmail));
    setName(savedName);
    setEmail(savedEmail);
  }, [savedName, savedEmail]);
  const ownLine = own ? `${own.name} <${own.email}>` : "Git has no name on this computer yet";
  // Both fields are needed, so it is saved once both are right and one of them is left.
  const keep = () => {
    const next: CommitAuthor = { name: name.trim(), email: email.trim() };
    if (!next.name || !EMAIL.test(next.email)) return;
    if (next.name === author?.name && next.email === author.email) return;
    void save({ author: next }, `Misty’s commits are now by ${next.name}`);
  };
  const wrong = Boolean(email.trim()) && !EMAIL.test(email.trim());
  return (
    <SettingsSection title="Commit author">
      <SettingsRow label="Use another author" description={author ? undefined : ownLine}>
        <Switch
          aria-label="Use another author"
          checked={open}
          disabled={busy}
          onCheckedChange={(on) => {
            setOpen(on);
            if (!on && author)
              void save({ author: null }, "Misty’s commits use Git’s own name again");
          }}
        />
      </SettingsRow>
      {open ? (
        <>
          <SettingsRow label="Name" sub>
            <Input
              aria-label="Author name"
              value={name}
              disabled={busy}
              onChange={(event) => setName(event.target.value)}
              onBlur={keep}
              onKeyDown={(event) => event.key === "Enter" && keep()}
            />
          </SettingsRow>
          <SettingsRow
            label="Email"
            description={wrong ? "Write a whole email address" : undefined}
            sub
          >
            <Input
              aria-label="Author email"
              type="email"
              value={email}
              disabled={busy}
              onChange={(event) => setEmail(event.target.value)}
              onBlur={keep}
              onKeyDown={(event) => event.key === "Enter" && keep()}
            />
          </SettingsRow>
        </>
      ) : null}
    </SettingsSection>
  );
}
