import { useState } from "react";
import { GitPullRequest, Link2Off, RefreshCw, GitCompareArrows } from "lucide-react";
import {
  Badge,
  Button,
  ListRow,
  MenuItem,
  OptionSelect,
  RowGroupSection,
  SearchablePicker,
  SettingsRow,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  chatPull,
  fixChecks,
  linkPull,
  pullChoices,
  rebasePull,
  setAutoFix,
  setAutoMerge,
  unlinkPull,
  type ChatPull,
  type ChatPullRequest,
  type MergeMethod,
  type PullChoice,
} from "@misty/agent-kit/build/fixes";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { fixWords, isOpenPull, mergeWords, methodName, pullBadge } from "./pullWords";
import {
  tellFailure,
  useReviewAction,
  useReviewChat,
  useReviewRead,
  type ReviewChat,
} from "./useReview";

export function useChatPull(chat: ReviewChat | undefined) {
  return useReviewRead<ChatPull>(
    "fixes",
    chat && !chat.refused ? `pull ${chat.host} ${chat.target.conversation}` : null,
    async (first) => {
      if (!chat) throw new Error("This chat is gone.");
      return chatPull({ ...chat.target, look: first }, chat.host);
    },
    { host: chat?.host ?? null, conversation: chat?.target.conversation },
  );
}

/** A chat's pull request with its switches, and why each of them does or doesn't go on. */
export function PullRequestControls({ threadId }: { threadId: string }) {
  const chat = useReviewChat(threadId);
  const { data, error, put, refresh } = useChatPull(chat);
  const { busy, run } = useReviewAction();
  if (!chat) return null;
  const change = (work: () => Promise<ChatPull>) =>
    void run(work).then((next) => next && put(next));
  const pull = data?.pull;
  const line = chat.refused || error || data?.problem;

  if (!pull)
    return (
      <RowGroupSection title="Pull request">
        <SettingsRow
          label={
            data?.branch
              ? `No pull request for ${data.branch}`
              : data
                ? "No pull request"
                : line
                  ? "Couldn’t read the pull request"
                  : "Looking for the pull request"
          }
          description={line || undefined}
        >
          {chat.refused ? undefined : (
            <LinkPull
              chat={chat}
              disabled={busy}
              onPick={(number) => change(() => linkPull({ ...chat.target, number }, chat.host))}
            />
          )}
        </SettingsRow>
      </RowGroupSection>
    );

  const badge = pullBadge(pull);
  const open = isOpenPull(pull);
  const unlink = () =>
    void run(() => unlinkPull(chat.target, chat.host)).then((next) => {
      if (!next) return;
      put(next);
      notify({
        message: `#${pull.number} is no longer linked to this chat`,
        action: {
          label: "Undo",
          onSelect: () =>
            void linkPull({ ...chat.target, number: pull.number }, chat.host)
              .then(async (linked) => {
                // Linking starts with the folder's own switches, so what was on here is put back.
                let last = linked;
                if (linked.pull && linked.pull.auto_fix !== pull.auto_fix)
                  last = await setAutoFix({ ...chat.target, on: pull.auto_fix }, chat.host);
                if (linked.pull && linked.pull.auto_merge !== pull.auto_merge)
                  last = await setAutoMerge(
                    { ...chat.target, on: pull.auto_merge, method: pull.method },
                    chat.host,
                  );
                put(last);
              })
              .catch(tellFailure),
        },
      });
    });
  const rebase = () =>
    void run(() => rebasePull(chat.target, chat.host)).then((done) => {
      if (!done) return;
      notify({ message: done.said });
      void refresh();
    });

  return (
    <RowGroupSection title="Pull request">
      <ListRow
        leading={GitPullRequest}
        label={`#${pull.number} ${pull.title}`}
        description={`${pull.head} into ${pull.base}`}
        badge={<Badge tone={badge.tone}>{badge.label}</Badge>}
        onOpen={() => void openExternalLink(pull.url)}
        menuLabel="Pull request actions"
        menu={
          <>
            <MenuItem icon={RefreshCw} label="Look again" onSelect={() => void refresh(true)} />
            {open ? (
              <MenuItem
                icon={GitCompareArrows}
                label={`Rebase on ${pull.base}`}
                disabled={busy}
                onSelect={rebase}
              />
            ) : null}
            <MenuItem
              icon={Link2Off}
              label="Unlink from this chat"
              disabled={busy}
              onSelect={unlink}
            />
          </>
        }
      />
      {open ? <Switches pull={pull} chat={chat} busy={busy} change={change} /> : null}
      {open && pull.failing.length > 0 ? (
        <SettingsRow label="Failing checks" description={pull.failing.join(", ")}>
          <Button
            size="sm"
            disabled={busy || !pull.can_fix_checks}
            onClick={() =>
              void run(() => fixChecks(chat.target, chat.host)).then((done) => {
                if (!done) return;
                notify({ message: "The chat works on the failing checks" });
                void refresh();
              })
            }
          >
            Fix checks
          </Button>
        </SettingsRow>
      ) : null}
      {pull.problem || error ? (
        <div className="px-3 pb-2">
          <Text size="caption" tone="danger" wrap>
            {pull.problem || error}
          </Text>
        </div>
      ) : null}
    </RowGroupSection>
  );
}

function Switches({
  pull,
  chat,
  busy,
  change,
}: {
  pull: ChatPullRequest;
  chat: ReviewChat;
  busy: boolean;
  change(work: () => Promise<ChatPull>): void;
}) {
  const stopped = pull.auto_fix && pull.stage === "stopped";
  const mergeStopped = pull.auto_merge && pull.merge_stage === "stopped";
  const fix = (on: boolean) => change(() => setAutoFix({ ...chat.target, on }, chat.host));
  const merge = (on: boolean, method?: MergeMethod) =>
    change(() => setAutoMerge({ ...chat.target, on, ...(method ? { method } : {}) }, chat.host));
  return (
    <>
      <SettingsRow label="Auto-fix" description={fixWords(pull)}>
        {stopped ? (
          <Button size="sm" variant="quiet" disabled={busy} onClick={() => fix(true)}>
            Go on
          </Button>
        ) : null}
        <Switch
          aria-label="Auto-fix"
          checked={pull.auto_fix}
          disabled={busy}
          onCheckedChange={fix}
        />
      </SettingsRow>
      <SettingsRow label="Auto-merge" description={mergeWords(pull)}>
        {mergeStopped ? (
          <Button size="sm" variant="quiet" disabled={busy} onClick={() => merge(true)}>
            Try again
          </Button>
        ) : null}
        {pull.auto_merge && pull.methods.length > 1 ? (
          <OptionSelect
            aria-label="How to merge"
            value={pull.method}
            disabled={busy}
            onValueChange={(next) => merge(true, next as MergeMethod)}
            options={pull.methods.map((method) => ({ value: method, label: methodName[method] }))}
          />
        ) : null}
        <Switch
          aria-label="Auto-merge"
          checked={pull.auto_merge}
          disabled={busy}
          onCheckedChange={(on) => merge(on)}
        />
      </SettingsRow>
    </>
  );
}

function LinkPull({
  chat,
  disabled,
  onPick,
}: {
  chat: ReviewChat;
  disabled: boolean;
  onPick(number: number): void;
}) {
  const [pulls, setPulls] = useState<PullChoice[]>();
  const load = () => {
    setPulls(undefined);
    const { conversation, checkout } = chat.target;
    pullChoices({ conversation, ...(checkout ? { checkout } : {}) }, chat.host)
      .then((found) => setPulls(found.pulls))
      .catch((error: unknown) => {
        setPulls([]);
        tellFailure(error);
      });
  };
  return (
    <SearchablePicker
      label="Link a pull request"
      searchLabel="Search pull requests"
      emptyLabel="No open pull requests match"
      variant="secondary"
      align="end"
      value={null}
      disabled={disabled}
      options={pulls?.map((pull) => ({
        value: String(pull.number),
        label: `#${pull.number} ${pull.title}`,
        detail: pull.head,
        keywords: [pull.head, pull.author],
      }))}
      onOpen={load}
      onPick={(value) => onPick(Number(value))}
    />
  );
}
