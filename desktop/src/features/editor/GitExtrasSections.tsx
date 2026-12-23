import { useState, type ReactNode } from "react";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  Input,
  ListRow,
  OptionSelect,
  Separator,
  Text,
  Textarea,
} from "@misty/ui";
import { relativeTime } from "@misty/work/git/forge_words";
import type {
  ProjectGitRecoveryPoint,
  ProjectGitRemoteInfo,
  ProjectGitStashEntry,
  ProjectGitTagInfo,
} from "./project_access";

export function GitStashesSection({
  stashes,
  busy,
  onSave,
  onApply,
  onDrop,
}: {
  stashes: readonly ProjectGitStashEntry[];
  busy: boolean;
  onSave(message: string, includeUntracked: boolean): Promise<boolean>;
  onApply(stash: ProjectGitStashEntry, pop: boolean): Promise<boolean>;
  onDrop(index: number): void;
}) {
  const [message, setMessage] = useState("");
  const [includeUntracked, setIncludeUntracked] = useState(true);

  return (
    <div className="flex flex-col gap-3">
      <div className="flex flex-col gap-2">
        <Field label="Stash message (optional)">
          <Input
            value={message}
            onChange={(e) => setMessage(e.target.value)}
            placeholder="Work in progress…"
          />
        </Field>
        <div className="flex items-center justify-between gap-2">
          <label className="flex cursor-pointer items-center gap-2">
            <Checkbox
              checked={includeUntracked}
              onCheckedChange={(v) => setIncludeUntracked(Boolean(v))}
            />
            <Text size="meta">Include untracked files</Text>
          </label>
          <Button
            variant="primary"
            disabled={busy}
            onClick={() =>
              void onSave(message.trim(), includeUntracked).then((ok) => {
                if (ok) setMessage("");
              })
            }
          >
            Stash changes
          </Button>
        </div>
      </div>
      <Separator />
      {stashes.length === 0 ? (
        <Text size="meta" tone="muted">
          No stashes saved in this repository.
        </Text>
      ) : (
        <div className="flex flex-col gap-1">
          {stashes.map((stash) => (
            <ListRow
              key={stash.oid}
              label={stash.message || `stash@{${stash.index}}`}
              description={stash.dateIso ? relativeTime(stash.dateIso) : undefined}
              trailing={
                <div className="flex items-center gap-1">
                  <Button
                    size="sm"
                    variant="quiet"
                    disabled={busy}
                    onClick={() => void onApply(stash, false)}
                  >
                    Apply
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={busy}
                    onClick={() => void onApply(stash, true)}
                  >
                    Pop
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy}
                    onClick={() => onDrop(stash.index)}
                  >
                    Drop
                  </Button>
                </div>
              }
            />
          ))}
        </div>
      )}
    </div>
  );
}

/** A name to change in place, under its row. */
function RenameRow({
  label,
  initial,
  busy,
  onRename,
  onClose,
}: {
  label: string;
  initial: string;
  busy: boolean;
  onRename(name: string): Promise<boolean>;
  onClose(): void;
}): ReactNode {
  const [name, setName] = useState(initial);
  return (
    <div className="flex items-center justify-end gap-2 px-2 pb-1">
      <Input
        value={name}
        onChange={(e) => setName(e.target.value)}
        aria-label={label}
        className="flex-1"
      />
      <Button size="sm" variant="quiet" onClick={onClose}>
        Cancel
      </Button>
      <Button
        size="sm"
        variant="primary"
        disabled={busy || !name.trim() || name.trim() === initial}
        onClick={() => void onRename(name.trim()).then((ok) => ok && onClose())}
      >
        Rename
      </Button>
    </div>
  );
}

export function GitTagsAndRemotesSection({
  mode,
  tags,
  remotes,
  busy,
  initialTagTarget,
  onCreateTag,
  onDeleteTag,
  onPushTag,
  onAddRemote,
  onRenameRemote,
  onRemoveRemote,
  onFetchRemote,
  onForcePush,
}: {
  mode: "tags" | "remotes";
  tags: readonly ProjectGitTagInfo[];
  remotes: readonly ProjectGitRemoteInfo[];
  busy: boolean;
  initialTagTarget?: string;
  onCreateTag(name: string, target: string, message: string): Promise<boolean>;
  onDeleteTag(name: string): void;
  onPushTag(name: string, remote?: string): Promise<boolean>;
  onAddRemote(name: string, url: string): Promise<boolean>;
  onRenameRemote(name: string, newName: string): Promise<boolean>;
  onRemoveRemote(name: string): void;
  onFetchRemote(name: string): Promise<boolean>;
  onForcePush(remote: string): void;
}) {
  const [tagName, setTagName] = useState("");
  const [tagTarget, setTagTarget] = useState(initialTagTarget ?? "");
  const [tagMessage, setTagMessage] = useState("");
  const [remoteName, setRemoteName] = useState("");
  const [remoteUrl, setRemoteUrl] = useState("");
  const [renaming, setRenaming] = useState<string | null>(null);
  const [pushTo, setPushTo] = useState<string>();
  const tagRemote =
    remotes.find((remote) => remote.name === pushTo) ??
    remotes.find((remote) => remote.name === "origin") ??
    remotes[0];

  if (mode === "tags") {
    return (
      <div className="flex flex-col gap-3">
        <div className="flex items-end gap-2">
          <Field label="Tag name" className="flex-1">
            <Input
              value={tagName}
              onChange={(e) => setTagName(e.target.value)}
              placeholder="v1.0.0"
            />
          </Field>
          <Field label="Commit (optional)" className="w-40">
            <Input
              value={tagTarget}
              onChange={(e) => setTagTarget(e.target.value)}
              placeholder="HEAD"
            />
          </Field>
        </div>
        <Field label="Annotation message (optional)">
          <Input
            value={tagMessage}
            onChange={(e) => setTagMessage(e.target.value)}
            placeholder="Leave empty for a lightweight tag"
          />
        </Field>
        <div className="flex justify-end">
          <Button
            variant="primary"
            disabled={busy || !tagName.trim()}
            onClick={() =>
              void onCreateTag(tagName.trim(), tagTarget.trim(), tagMessage.trim()).then((ok) => {
                if (!ok) return;
                setTagName("");
                setTagMessage("");
              })
            }
          >
            Create tag
          </Button>
        </div>
        <Separator />
        {tags.length > 0 && remotes.length > 1 && tagRemote ? (
          <Field label="Push tags to" className="w-48">
            <OptionSelect
              value={tagRemote.name}
              onValueChange={setPushTo}
              options={remotes.map(({ name }) => ({ value: name, label: name }))}
            />
          </Field>
        ) : null}
        {tags.length === 0 ? (
          <Text size="meta" tone="muted">
            No tags in this repository.
          </Text>
        ) : (
          <div className="flex flex-col gap-1">
            {tags.map((tag) => (
              <ListRow
                key={tag.name}
                label={tag.name}
                description={tag.message || tag.targetOid.slice(0, 7)}
                badge={tag.annotated ? <Badge tone="violet">Annotated</Badge> : undefined}
                trailing={
                  <div className="flex items-center gap-1">
                    {tagRemote ? (
                      <Button
                        size="sm"
                        variant="quiet"
                        disabled={busy}
                        onClick={() => void onPushTag(tag.name, tagRemote.name)}
                      >
                        Push to {tagRemote.name}
                      </Button>
                    ) : null}
                    <Button
                      size="sm"
                      variant="danger"
                      disabled={busy}
                      onClick={() => onDeleteTag(tag.name)}
                    >
                      Delete
                    </Button>
                  </div>
                }
              />
            ))}
          </div>
        )}
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-3">
      <div className="flex items-end gap-2">
        <Field label="Remote name" className="w-36">
          <Input
            value={remoteName}
            onChange={(e) => setRemoteName(e.target.value)}
            placeholder="upstream"
          />
        </Field>
        <Field label="URL" className="flex-1">
          <Input
            value={remoteUrl}
            onChange={(e) => setRemoteUrl(e.target.value)}
            placeholder="https://github.com/org/repo.git"
          />
        </Field>
      </div>
      <div className="flex justify-end">
        <Button
          variant="primary"
          disabled={busy || !remoteName.trim() || !remoteUrl.trim()}
          onClick={() =>
            void onAddRemote(remoteName.trim(), remoteUrl.trim()).then((ok) => {
              if (!ok) return;
              setRemoteName("");
              setRemoteUrl("");
            })
          }
        >
          Add remote
        </Button>
      </div>
      <Separator />
      {remotes.length === 0 ? (
        <Text size="meta" tone="muted">
          No remotes configured.
        </Text>
      ) : (
        <div className="flex flex-col gap-1">
          {remotes.map((remote) => (
            <div key={remote.name} className="flex flex-col gap-1.5">
              <ListRow
                label={remote.name}
                description={remote.fetchUrl || remote.pushUrl}
                trailing={
                  <div className="flex items-center gap-1">
                    <Button
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      onClick={() => void onFetchRemote(remote.name)}
                    >
                      Fetch
                    </Button>
                    <Button
                      size="sm"
                      variant="secondary"
                      disabled={busy}
                      onClick={() => onForcePush(remote.name)}
                    >
                      Force push
                    </Button>
                    <Button
                      size="sm"
                      variant="quiet"
                      disabled={busy}
                      onClick={() => setRenaming(remote.name)}
                    >
                      Rename
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      disabled={busy}
                      onClick={() => onRemoveRemote(remote.name)}
                    >
                      Remove
                    </Button>
                  </div>
                }
              />
              {renaming === remote.name ? (
                <RenameRow
                  label="New remote name"
                  initial={remote.name}
                  busy={busy}
                  onRename={(name) => onRenameRemote(remote.name, name)}
                  onClose={() => setRenaming(null)}
                />
              ) : null}
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

export function GitAmendAndRecoverySection({
  mode,
  points,
  busy,
  onAmend,
  onUndo,
}: {
  mode: "amend" | "recovery";
  points: readonly ProjectGitRecoveryPoint[];
  busy: boolean;
  onAmend(message: string, stageAll: boolean): void;
  onUndo(point: ProjectGitRecoveryPoint): void;
}) {
  const [message, setMessage] = useState("");
  const [stageAll, setStageAll] = useState(false);

  if (mode === "amend") {
    return (
      <div className="flex flex-col gap-3">
        <Field label="Updated commit message (leave empty to keep existing)">
          <Textarea
            rows={3}
            value={message}
            onChange={(e) => setMessage(e.target.value)}
            placeholder="Optional new commit message…"
          />
        </Field>
        <div className="flex items-center justify-between gap-2">
          <label className="flex cursor-pointer items-center gap-2">
            <Checkbox checked={stageAll} onCheckedChange={(v) => setStageAll(Boolean(v))} />
            <Text size="meta">Stage all modified tracked files</Text>
          </label>
          <Button
            variant="primary"
            disabled={busy}
            onClick={() => onAmend(message.trim(), stageAll)}
          >
            Preview amend
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <Text size="meta" tone="muted" wrap>
        Undo takes back one action and keeps the work you did after it. You see what it will do
        first.
      </Text>
      {points.length === 0 ? (
        <Text size="meta" tone="muted">
          Nothing to undo yet.
        </Text>
      ) : (
        <div className="flex flex-col gap-1">
          {points.map((point) => (
            <ListRow
              key={point.id}
              label={point.action}
              description={`${point.branch ? `${point.branch}, ` : ""}${point.headOid.slice(0, 7)}, ${relativeTime(new Date(point.createdAtMs).toISOString())}`}
              trailing={
                <Button size="sm" variant="secondary" disabled={busy} onClick={() => onUndo(point)}>
                  Undo…
                </Button>
              }
            />
          ))}
        </div>
      )}
    </div>
  );
}
