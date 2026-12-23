import { useState } from "react";
import { Badge, Button, Checkbox, Field, Input, ListRow, Separator, Text, Textarea } from "@misty/ui";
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
  onSave(message: string, includeUntracked: boolean): Promise<void>;
  onApply(index: number, pop: boolean): Promise<void>;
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
            onClick={() => void onSave(message.trim(), includeUntracked).then(() => setMessage(""))}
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
                    onClick={() => void onApply(stash.index, false)}
                  >
                    Apply
                  </Button>
                  <Button
                    size="sm"
                    variant="secondary"
                    disabled={busy}
                    onClick={() => void onApply(stash.index, true)}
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

export function GitTagsAndRemotesSection({
  mode,
  tags,
  remotes,
  busy,
  initialTagTarget,
  onCreateTag,
  onDeleteTag,
  onAddRemote,
  onRemoveRemote,
  onFetchRemote,
  onForcePush,
}: {
  mode: "tags" | "remotes";
  tags: readonly ProjectGitTagInfo[];
  remotes: readonly ProjectGitRemoteInfo[];
  busy: boolean;
  initialTagTarget?: string;
  onCreateTag(name: string, target: string, message: string): Promise<void>;
  onDeleteTag(name: string): void;
  onAddRemote(name: string, url: string): Promise<void>;
  onRemoveRemote(name: string): Promise<void>;
  onFetchRemote(name: string): Promise<void>;
  onForcePush(remote: string): void;
}) {
  const [tagName, setTagName] = useState("");
  const [tagTarget, setTagTarget] = useState(initialTagTarget ?? "");
  const [tagMessage, setTagMessage] = useState("");
  const [remoteName, setRemoteName] = useState("");
  const [remoteUrl, setRemoteUrl] = useState("");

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
              void onCreateTag(tagName.trim(), tagTarget.trim(), tagMessage.trim()).then(() => {
                setTagName("");
                setTagMessage("");
              })
            }
          >
            Create tag
          </Button>
        </div>
        <Separator />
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
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy}
                    onClick={() => onDeleteTag(tag.name)}
                  >
                    Delete
                  </Button>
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
            void onAddRemote(remoteName.trim(), remoteUrl.trim()).then(() => {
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
            <ListRow
              key={remote.name}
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
                    Safe force push
                  </Button>
                  <Button
                    size="sm"
                    variant="danger"
                    disabled={busy}
                    onClick={() => void onRemoveRemote(remote.name)}
                  >
                    Remove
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
  onUndo(point: ProjectGitRecoveryPoint): Promise<void>;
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
          <Button variant="primary" disabled={busy} onClick={() => onAmend(message.trim(), stageAll)}>
            Preview amend
          </Button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex flex-col gap-2">
      <Text size="meta" tone="muted" wrap>
        Every history-changing Git action saves a pinned recovery point before running. Restoring a
        point brings back your previous branch, commit, and uncommitted changes.
      </Text>
      {points.length === 0 ? (
        <Text size="meta" tone="muted">
          No recovery points saved in this repository yet.
        </Text>
      ) : (
        <div className="flex flex-col gap-1">
          {points.map((point) => (
            <ListRow
              key={point.id}
              label={point.action}
              description={`${point.branch ? `${point.branch}, ` : ""}${point.headOid.slice(0, 7)}, ${relativeTime(new Date(point.createdAtMs).toISOString())}`}
              trailing={
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={busy}
                  onClick={() => void onUndo(point)}
                >
                  Undo to here
                </Button>
              }
            />
          ))}
        </div>
      )}
    </div>
  );
}
