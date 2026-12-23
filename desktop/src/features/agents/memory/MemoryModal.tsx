import { useEffect, useState } from "react";
import { Globe, Lock, Plus, Trash2 } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  IconButton,
  Input,
  PaneLoading,
  RowTools,
  Text,
  Textarea,
  TreeRow,
  notify,
  useConfirmDelete,
} from "@misty/ui";
import { memoryAPI, type OwnerMemoryItem, type SpaceMemoryPublication } from "./memory_api";

const errorText = (error: unknown) => (error instanceof Error ? error.message : String(error));

type Entry =
  { scope: "private"; item: OwnerMemoryItem } | { scope: "space"; item: SpaceMemoryPublication };

interface Draft {
  scope: Entry["scope"];
  title: string;
  body: string;
}

const blank: Draft = { scope: "private", title: "", body: "" };

/** Private memory, and what the Space keeps for everyone and every Bot in it. */
export function MemoryModal({ spaceId, onClose }: { spaceId?: string; onClose(): void }) {
  const { confirm, dialog } = useConfirmDelete();
  const [entries, setEntries] = useState<Entry[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [selectedId, setSelectedId] = useState("");
  const [draft, setDraft] = useState<Draft | null>(null);
  const [saving, setSaving] = useState(false);

  useEffect(() => {
    let active = true;
    setLoading(true);
    setError("");
    void Promise.all([
      memoryAPI.listPrivateMemory(),
      spaceId ? memoryAPI.listSpacePublications(spaceId) : [],
    ])
      .then(([mine, shared]) => {
        if (!active) return;
        setEntries([
          ...mine.map((item): Entry => ({ scope: "private", item })),
          ...shared.map((item): Entry => ({ scope: "space", item })),
        ]);
      })
      .catch((reason: unknown) => active && setError(errorText(reason)))
      .finally(() => active && setLoading(false));
    return () => {
      active = false;
    };
  }, [spaceId, attempt]);

  const selected = entries.find((entry) => entry.item.id === selectedId);

  const open = (entry: Entry) => {
    setSelectedId(entry.item.id);
    setDraft({ scope: entry.scope, title: entry.item.title, body: entry.item.body });
  };
  const compose = () => {
    setSelectedId("");
    setDraft(blank);
  };

  const write = async (next: Draft): Promise<Entry> => {
    const text = { title: next.title.trim(), body: next.body.trim() };
    if (next.scope === "private") {
      const item = selected
        ? await memoryAPI.updatePrivateMemory(selected.item.id, {
            ...text,
            expected_revision: selected.item.revision,
          })
        : await memoryAPI.createPrivateMemory(text);
      return { scope: "private", item };
    }
    const item = selected
      ? await memoryAPI.correctSpaceMemory(spaceId!, selected.item.id, {
          ...text,
          expected_revision: selected.item.revision,
        })
      : await memoryAPI.publishSpaceMemory(spaceId!, text);
    return { scope: "space", item };
  };

  const save = async () => {
    if (!draft) return;
    setSaving(true);
    try {
      const saved = await write(draft);
      setEntries((all) => [
        saved,
        ...all.filter(({ item }) => item.id !== saved.item.id && item.id !== selectedId),
      ]);
      open(saved);
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      setSaving(false);
    }
  };

  const remove = ({ scope, item }: Entry) =>
    void confirm({
      title: `Delete "${item.title}"?`,
      what:
        scope === "space"
          ? "Everyone in this Space and its Bots stop seeing it. This can't be undone."
          : "Your Bots stop seeing it. This can't be undone.",
      onConfirm: async () => {
        await (scope === "space"
          ? memoryAPI.withdrawSpaceMemory(spaceId!, item.id)
          : memoryAPI.deletePrivateMemory(item.id));
        setEntries((all) => all.filter((entry) => entry.item.id !== item.id));
        if (selectedId === item.id) {
          setSelectedId("");
          setDraft(null);
        }
      },
    });

  const group = (scope: Entry["scope"], label: string) => {
    const own = entries.filter((entry) => entry.scope === scope);
    if (own.length === 0) return null;
    const Icon = scope === "space" ? Globe : Lock;
    return (
      <div className="flex flex-col">
        <Text size="meta" tone="muted" className="px-2 py-1">
          {label}
        </Text>
        {own.map((entry) => (
          <TreeRow
            key={entry.item.id}
            label={entry.item.title}
            depth={0}
            icon={<Icon />}
            selected={entry.item.id === selectedId}
            onOpen={() => open(entry)}
            end={
              <RowTools reveal="hover">
                <IconButton label={`Delete ${entry.item.title}`} onClick={() => remove(entry)}>
                  <Trash2 />
                </IconButton>
              </RowTools>
            }
          />
        ))}
      </div>
    );
  };

  const list = loading ? (
    <PaneLoading label="Loading memory" />
  ) : error ? (
    <ErrorState
      inline
      title="Memory couldn't load"
      line={error}
      action={{ label: "Try again", onClick: () => setAttempt((count) => count + 1) }}
    />
  ) : entries.length === 0 ? (
    <EmptyState inline title="Nothing saved yet" />
  ) : (
    <>
      {group("private", "Private")}
      {group("space", "This Space")}
    </>
  );

  const changed =
    draft && (draft.title !== selected?.item.title || draft.body !== selected?.item.body);

  return (
    <>
      <Dialog open onOpenChange={(next) => !next && onClose()}>
        <DialogContent size="media" aria-describedby={undefined}>
          <DialogHeader>
            <DialogTitle>Memory</DialogTitle>
          </DialogHeader>
          <DialogBody>
            <FramedPage
              autoSaveId="memory"
              start={{
                id: "memory-list",
                label: "Resize the list",
                width: 260,
                keep: true,
                header: (
                  <FramedBar
                    start={
                      <Button variant="quiet" icon={Plus} onClick={compose}>
                        New memory
                      </Button>
                    }
                  />
                ),
                content: <div className="min-h-0 flex-1 overflow-y-auto p-2">{list}</div>,
              }}
            >
              {draft ? (
                <section
                  aria-label="Memory editor"
                  className="flex min-h-0 min-w-0 flex-1 flex-col gap-3 p-3"
                >
                  {!selected && spaceId ? (
                    <ChoiceGroup
                      label="Who can see it"
                      size="sm"
                      fill
                      value={draft.scope}
                      onChange={(scope) => setDraft({ ...draft, scope })}
                      options={[
                        { value: "private", label: "Private" },
                        { value: "space", label: "This Space" },
                      ]}
                    />
                  ) : null}
                  <Text size="caption" tone="muted">
                    {draft.scope === "space"
                      ? "Everyone in this Space and every Bot here can read it."
                      : "Only you and your Bots can read it."}
                  </Text>
                  <Input
                    value={draft.title}
                    onChange={(event) => setDraft({ ...draft, title: event.target.value })}
                    placeholder="Title"
                    aria-label="Memory title"
                  />
                  <Textarea
                    value={draft.body}
                    onChange={(event) => setDraft({ ...draft, body: event.target.value })}
                    placeholder="What to remember"
                    aria-label="Memory text"
                    className="min-h-32 flex-1 resize-none"
                  />
                  <div className="flex shrink-0 justify-end">
                    <Button
                      variant="primary"
                      disabled={!draft.title.trim() || !draft.body.trim() || !changed || saving}
                      onClick={() => void save()}
                    >
                      Save
                    </Button>
                  </div>
                </section>
              ) : (
                <EmptyState
                  title="No memory selected"
                  action={{ label: "New memory", onClick: compose }}
                />
              )}
            </FramedPage>
          </DialogBody>
        </DialogContent>
      </Dialog>
      {dialog}
    </>
  );
}
