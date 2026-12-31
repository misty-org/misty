import { useEffect, useMemo, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  DiffView,
  EmptyState,
  ErrorState,
  Field,
  FieldError,
  Input,
  notify,
  OptionSelect,
  PaneLoading,
  Textarea,
  workspaceChanges,
} from "@misty-ui/desktop";
import { disk, type TextFile } from "@/features/file-access";
import { countText, messageOf } from "@/features/file-manager/format";
import { nameOf, parentOf } from "@/features/file-manager/model";
import { mergeText, type Take } from "@/features/file-manager/transfers/textMerge";

const takes = [
  { value: "left", label: "Left" },
  { value: "right", label: "Right" },
  { value: "both", label: "Both" },
] as const;

const views = [
  { value: "changes", label: "Changes" },
  { value: "result", label: "Result" },
] as const;

type SaveTo = "left" | "right" | "new";

interface Pair {
  left: TextFile;
  right: TextFile;
}

const mergedName = (path: string) => {
  const name = nameOf(path);
  const dot = name.lastIndexOf(".");
  return dot > 0 ? `${name.slice(0, dot)} merged${name.slice(dot)}` : `${name} merged`;
};

interface Names {
  left: string;
  right: string;
}

function MergeBody({
  paths,
  pair,
  onSaved,
  onReload,
  onClose,
  onEdited,
}: {
  paths: Names;
  pair: Pair;
  onSaved(): void;
  onReload(): void;
  onClose(): void;
  /** Whether there is text typed by hand that closing would lose. */
  onEdited(edited: boolean): void;
}) {
  const { left, right } = pair;
  const changes = useMemo(
    () => workspaceChanges(nameOf(paths.right), left.text, right.text),
    [paths.right, left.text, right.text],
  );
  const [taken, setTaken] = useState<(Take | undefined)[]>([]);
  const [typed, setTyped] = useState<string | null>(null);
  const [view, setView] = useState<"changes" | "result">("changes");
  const [to, setTo] = useState<SaveTo>("left");
  const [name, setName] = useState(() => mergedName(paths.left));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const result = useMemo(
    () => typed ?? mergeText(right.text, changes, taken),
    [typed, right.text, changes, taken],
  );
  const type = (text: string | null) => {
    setTyped(text);
    onEdited(text !== null);
  };
  const unchanged = to !== "new" && result === pair[to].text;

  const save = async () => {
    setBusy(true);
    setError("");
    try {
      if (to === "new") {
        await disk.saveTextAs(parentOf(paths.left), name.trim(), result, paths.left);
        notify({ message: `Saved as ${name.trim()}.` });
        onSaved();
        onClose();
        return;
      }
      await disk.saveText(paths[to], result, pair[to].stamp);
      notify({ message: `Saved ${nameOf(paths[to])}. The version from before is kept.` });
      onSaved();
      type(null);
      onReload();
    } catch (cause) {
      setError(messageOf(cause, "The text couldn't be saved."));
      setBusy(false);
    }
  };

  const notes = changes.map((change, index) => ({
    at: change.marker,
    content: (
      <ChoiceGroup
        label={`Change ${index + 1} of ${changes.length}`}
        size="sm"
        value={taken[index] ?? "left"}
        options={takes}
        disabled={typed !== null || busy}
        onChange={(take) =>
          setTaken((now) => {
            const next = [...now];
            next[index] = take;
            return next;
          })
        }
      />
    ),
  }));
  const target = [
    { value: "left", label: `${nameOf(paths.left)} on the left` },
    { value: "right", label: `${nameOf(paths.right)} on the right` },
    { value: "new", label: "A new file" },
  ];

  return (
    <>
      <DialogBody>
        <div className="flex size-full min-h-0 flex-col gap-3 p-4">
          <ChoiceGroup label="Show" value={view} options={views} onChange={setView} />
          <div className="min-h-0 flex-1 overflow-auto">
            {view === "result" ? (
              <Textarea
                variant="code"
                aria-label="The merged text"
                className="min-h-full"
                value={result}
                disabled={busy}
                onChange={(event) => type(event.target.value)}
              />
            ) : changes.length ? (
              <DiffView
                input={{ path: nameOf(paths.right), before: left.text, after: right.text }}
                layout="split"
                header={false}
                wrap
                lineNotes={notes}
              />
            ) : (
              <EmptyState inline title="The text in both files is the same" />
            )}
          </div>
          <div className="grid grid-cols-2 gap-3">
            <Field label="Save to">
              <OptionSelect
                value={to}
                options={target}
                onValueChange={(value) => setTo(value as SaveTo)}
              />
            </Field>
            {to === "new" ? (
              <Field label="Name">
                <Input value={name} onChange={(event) => setName(event.target.value)} />
              </Field>
            ) : null}
          </div>
          {error ? <FieldError message={error} /> : null}
        </div>
      </DialogBody>
      <DialogFooter>
        {error ? (
          <Button variant="quiet" disabled={busy} onClick={onReload}>
            Compare again
          </Button>
        ) : null}
        {typed !== null ? (
          <Button variant="quiet" disabled={busy} onClick={() => type(null)}>
            Discard
          </Button>
        ) : (
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Close
          </Button>
        )}
        <Button
          variant="primary"
          disabled={busy || unchanged || (to === "new" && !name.trim())}
          onClick={() => void save()}
        >
          Save
        </Button>
      </DialogFooter>
    </>
  );
}

/** Two text files side by side, with a way to put them together into one of them or a new file. */
export function TextCompareDialog({
  left,
  right,
  onSaved,
  onClose,
}: {
  left: string;
  right: string;
  onSaved(): void;
  onClose(): void;
}) {
  const [pair, setPair] = useState<Pair | null>(null);
  const [error, setError] = useState("");
  const [attempt, setAttempt] = useState(0);
  const [edited, setEdited] = useState(false);
  useEffect(() => {
    let live = true;
    setPair(null);
    setError("");
    setEdited(false);
    void Promise.all([disk.readText(left), disk.readText(right)]).then(
      ([first, second]) => live && setPair({ left: first, right: second }),
      (cause) => live && setError(messageOf(cause, "The files couldn't be compared.")),
    );
    return () => {
      live = false;
    };
  }, [left, right, attempt]);
  const again = () => setAttempt((count) => count + 1);
  const count = useMemo(
    () =>
      pair ? workspaceChanges(nameOf(right), pair.left.text, pair.right.text).length : undefined,
    [pair, right],
  );

  return (
    <Dialog open onOpenChange={(open) => !open && !edited && onClose()}>
      <DialogContent size="media">
        <DialogHeader>
          <DialogTitle>{`Compare ${nameOf(left)} and ${nameOf(right)}`}</DialogTitle>
          <DialogDescription>
            {count === undefined
              ? "Two files side by side."
              : `${countText(count, "change")}. Choose what to take for each, or type in the result.`}
          </DialogDescription>
        </DialogHeader>
        {pair ? (
          <MergeBody
            key={`${pair.left.stamp} ${pair.right.stamp} ${attempt}`}
            paths={{ left, right }}
            pair={pair}
            onSaved={onSaved}
            onReload={again}
            onClose={onClose}
            onEdited={setEdited}
          />
        ) : (
          <>
            <DialogBody>
              {error ? (
                <ErrorState
                  inline
                  title="These files can't be compared line by line"
                  line={error}
                  action={{ label: "Try again", variant: "secondary", onClick: again }}
                />
              ) : (
                <PaneLoading label="Comparing files" inline />
              )}
            </DialogBody>
            <DialogFooter>
              <Button variant="quiet" onClick={onClose}>
                Close
              </Button>
            </DialogFooter>
          </>
        )}
      </DialogContent>
    </Dialog>
  );
}
