import { Pencil, RotateCcw } from "lucide-react";
import { useEffect, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FieldError,
  IconButton,
  Input,
  ListRow,
  PaneLoading,
  OptionSelect,
} from "@misty-ui/desktop";
import { disk, type Failure, type RenamePreview, type RenameRule } from "@/features/file-access";
import { countText, messageOf } from "@/features/file-manager/format";
import { noSteps, stepsOf } from "@misty/work/files/renameSteps";
import { RenameSteps } from "./RenameSteps";

type RuleKind = RenameRule["kind"];

const ruleKinds = [
  { value: "replace", label: "Replace text" },
  { value: "add", label: "Add text" },
  { value: "format", label: "Format" },
  { value: "steps", label: "Combine" },
] as const;

const places = [
  { value: "before", label: "Before name" },
  { value: "after", label: "After name" },
];

const stays = (row: RenamePreview) =>
  row.problem ? `${row.problem}: stays as it is` : "Name taken: stays as it is";

export function BatchRenameDialog({
  paths,
  onDone,
  onClose,
}: {
  paths: string[];
  onDone(created: string[], failed: Failure[]): void;
  onClose(): void;
}) {
  const [kind, setKind] = useState<RuleKind>("replace");
  const [find, setFind] = useState("");
  const [replace, setReplace] = useState("");
  const [text, setText] = useState("");
  const [base, setBase] = useState("");
  const [start, setStart] = useState("1");
  const [at, setAt] = useState<"before" | "after">("after");
  const [steps, setSteps] = useState(noSteps);
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [typing, setTyping] = useState<string | null>(null);
  const [previewed, setPreviewed] = useState<{ key: string; rows: RenamePreview[] } | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");

  const rule: RenameRule =
    kind === "replace"
      ? { kind, find, replace }
      : kind === "add"
        ? { kind, text, at }
        : kind === "format"
          ? { kind, base, start: Math.max(0, Number.parseInt(start, 10) || 0), at }
          : {
              kind,
              steps: stepsOf(steps),
              typed: Object.entries(typed).map(([path, name]) => ({ path, name })),
            };
  const ruleKey = JSON.stringify(rule);
  const pathsKey = paths.join("\n");
  const preview = previewed?.rows ?? null;
  // The names shown are still those of the rule before.
  const unseen = previewed?.key !== ruleKey;

  useEffect(() => {
    let live = true;
    const timer = setTimeout(() => {
      void disk.renamePreview(paths, JSON.parse(ruleKey) as RenameRule).then(
        (rows) => {
          if (!live) return;
          setPreviewed({ key: ruleKey, rows });
          setError("");
        },
        (cause) => live && setError(messageOf(cause, "The new names couldn't be worked out.")),
      );
    }, 150);
    return () => {
      live = false;
      clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [pathsKey, ruleKey]);

  const changes = preview?.filter((row) => !row.clash && row.from !== row.to).length ?? 0;
  const apply = async () => {
    setBusy(true);
    setError("");
    try {
      const result = await disk.renameMany(paths, rule);
      // The list already said these names are taken, so they aren't news.
      const said = previewed?.key === ruleKey ? previewed.rows : [];
      const clashes = new Set(paths.filter((_, index) => said[index]?.clash));
      const failed = result.failed.filter((each) => !clashes.has(each.path));
      if (failed.length && !result.created.length) throw new Error(failed[0].error);
      onDone(result.created, failed);
    } catch (cause) {
      setError(messageOf(cause, "The items couldn't be renamed."));
      setBusy(false);
    }
  };

  const type = (path: string, name: string | null) =>
    setTyped((now) => {
      const next = { ...now };
      if (name === null) delete next[path];
      else next[path] = name;
      return next;
    });
  const nameTools = (path: string, row: RenamePreview) =>
    path in typed ? (
      <IconButton
        label={`Undo the name typed for ${row.from}`}
        onClick={() => {
          type(path, null);
          setTyping(null);
        }}
      >
        <RotateCcw />
      </IconButton>
    ) : (
      <IconButton
        label={`Type a name for ${row.from}`}
        onClick={() => {
          type(path, row.to || row.from);
          setTyping(path);
        }}
      >
        <Pencil />
      </IconButton>
    );

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="md" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Rename ${countText(paths.length)}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-4 py-1">
            <ChoiceGroup label="Rule" value={kind} options={ruleKinds} onChange={setKind} fill />
            {kind === "replace" ? (
              <>
                <Field label="Find">
                  <Input autoFocus value={find} onChange={(event) => setFind(event.target.value)} />
                </Field>
                <Field label="Replace with">
                  <Input value={replace} onChange={(event) => setReplace(event.target.value)} />
                </Field>
              </>
            ) : kind === "add" ? (
              <Field label="Text">
                <Input autoFocus value={text} onChange={(event) => setText(event.target.value)} />
              </Field>
            ) : kind === "steps" ? (
              <RenameSteps form={steps} onChange={setSteps} />
            ) : (
              <>
                <Field label="Name">
                  <Input autoFocus value={base} onChange={(event) => setBase(event.target.value)} />
                </Field>
                <Field label="Start numbers at">
                  <Input
                    inputMode="numeric"
                    value={start}
                    onChange={(event) => setStart(event.target.value)}
                  />
                </Field>
              </>
            )}
            {kind === "add" || kind === "format" ? (
              <Field label="Where">
                <OptionSelect
                  value={at}
                  options={places}
                  onValueChange={(value) => setAt(value === "before" ? "before" : "after")}
                />
              </Field>
            ) : null}
            {preview === null && error ? null : preview === null ? (
              <PaneLoading label="Working out the new names" inline />
            ) : (
              <ul className="m-0 grid list-none gap-0.5 p-0" aria-label="New names">
                {preview.map((row, index) => (
                  <li key={paths[index] ?? row.from}>
                    {kind === "steps" && typing === paths[index] ? (
                      <Input
                        autoFocus
                        aria-label={`New name for ${row.from}`}
                        value={typed[typing] ?? ""}
                        onChange={(event) => type(typing, event.target.value)}
                        onBlur={() => setTyping(null)}
                        onKeyDown={(event) => {
                          if (event.key === "Enter") setTyping(null);
                        }}
                      />
                    ) : (
                      <ListRow
                        label={row.to || row.from}
                        description={row.clash ? stays(row) : row.from}
                        trailing={
                          kind === "steps" && paths[index]
                            ? nameTools(paths[index], row)
                            : undefined
                        }
                      />
                    )}
                  </li>
                ))}
              </ul>
            )}
            {error ? <FieldError message={error} /> : null}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || unseen || changes === 0}
            onClick={() => void apply()}
          >
            Rename
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
