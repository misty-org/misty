import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ErrorState,
  Field,
  FieldError,
  ListRow,
  PaneLoading,
  OptionSelect,
  RowGroupSection,
  RowGroupStack,
} from "@misty-ui/desktop";
import {
  disk,
  type MergePolicy,
  type OrganizeBy,
  type Period,
  type Plan,
} from "@/features/file-access";
import { countText, messageOf } from "@/features/file-manager/format";
import { nameOf } from "@/features/file-manager/model";

export type ArrangeAsk =
  | { kind: "organize"; dir: string }
  | { kind: "flatten"; dir: string }
  | { kind: "merge"; folders: [string, string] };

const byOptions: { value: OrganizeBy; label: string }[] = [
  { value: "taken", label: "Date taken" },
  { value: "modified", label: "Date modified" },
  { value: "kind", label: "Kind" },
  { value: "extension", label: "Extension" },
];

const periodOptions: { value: Period; label: string }[] = [
  { value: "year", label: "Year" },
  { value: "month", label: "Month" },
  { value: "day", label: "Day" },
];

const policyOptions: { value: MergePolicy; label: string }[] = [
  { value: "keep-newer", label: "Keep the newer" },
  { value: "keep-both", label: "Keep both" },
  { value: "replace", label: "Replace" },
  { value: "skip", label: "Skip" },
];

const SHOWN = 200;

/** What the list doesn't show: what stays, what goes to the Trash, and how much more there is. */
function planText(plan: Plan, kind: ArrangeAsk["kind"]): string {
  const { moves, skipped, trashAfter } = plan;
  return [
    moves.length > SHOWN ? `The first ${SHOWN} are listed.` : "",
    moves.some((move) => move.replace) ? "Replaced items go to the Trash." : "",
    skipped.length
      ? `${countText(skipped.length, "item")} ${skipped.length === 1 ? "stays" : "stay"} in place, hidden ones included.`
      : "",
    trashAfter.length
      ? kind === "merge"
        ? "The other folder goes to the Trash if nothing is left in it."
        : "Folders with nothing left in them go to the Trash."
      : "",
  ]
    .filter(Boolean)
    .join(" ");
}

export function ArrangeDialog({
  ask,
  onApply,
  onClose,
}: {
  ask: ArrangeAsk;
  /** False when the person stopped it, so the dialog stays. */
  onApply(plan: Plan, title: string, dir: string): Promise<boolean>;
  onClose(): void;
}) {
  const [by, setBy] = useState<OrganizeBy>("taken");
  const [period, setPeriod] = useState<Period>("month");
  const [policy, setPolicy] = useState<MergePolicy>("keep-newer");
  const [into, setInto] = useState(ask.kind === "merge" ? ask.folders[1] : "");
  const [plan, setPlan] = useState<Plan | null>(null);
  const [error, setError] = useState("");
  const [refusal, setRefusal] = useState("");
  const [busy, setBusy] = useState(false);

  const from =
    ask.kind === "merge" ? (ask.folders[0] === into ? ask.folders[1] : ask.folders[0]) : "";
  const dir = ask.kind === "merge" ? into : ask.dir;
  const key =
    ask.kind === "organize"
      ? `${ask.dir}:${by}:${period}`
      : ask.kind === "flatten"
        ? ask.dir
        : `${from}:${into}:${policy}`;

  useEffect(() => {
    let live = true;
    setPlan(null);
    setError("");
    setRefusal("");
    const asked =
      ask.kind === "organize"
        ? disk.organizePlan(ask.dir, by, period)
        : ask.kind === "flatten"
          ? disk.flattenPlan(ask.dir)
          : disk.mergePlan(from, into, policy);
    void asked.then(
      (made) => live && setPlan(made),
      (cause) => live && setError(messageOf(cause, "The plan couldn't be made.")),
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key]);

  const title =
    ask.kind === "organize"
      ? `Organize “${nameOf(ask.dir)}”`
      : ask.kind === "flatten"
        ? `Flatten “${nameOf(ask.dir)}”`
        : `Merge “${nameOf(from)}” into “${nameOf(into)}”`;
  const apply = async () => {
    if (!plan) return;
    setBusy(true);
    setRefusal("");
    try {
      if (await onApply(plan, title, dir)) onClose();
    } catch (cause) {
      setRefusal(messageOf(cause, "That couldn't be done."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="lg" layout="scroll" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <RowGroupStack>
            {ask.kind === "organize" ? (
              <div className="grid grid-cols-2 gap-4">
                <Field label="Sort into folders by">
                  <OptionSelect
                    value={by}
                    options={byOptions}
                    onValueChange={(next) => setBy(next as OrganizeBy)}
                  />
                </Field>
                {by === "taken" || by === "modified" ? (
                  <Field label="One folder for each">
                    <OptionSelect
                      value={period}
                      options={periodOptions}
                      onValueChange={(next) => setPeriod(next as Period)}
                    />
                  </Field>
                ) : null}
              </div>
            ) : null}
            {ask.kind === "merge" ? (
              <div className="grid grid-cols-2 gap-4">
                <Field label="Into">
                  <OptionSelect
                    value={into}
                    options={ask.folders.map((folder) => ({
                      value: folder,
                      label: nameOf(folder),
                    }))}
                    onValueChange={setInto}
                  />
                </Field>
                <Field label="When a name is taken">
                  <OptionSelect
                    value={policy}
                    options={policyOptions}
                    onValueChange={(next) => setPolicy(next as MergePolicy)}
                  />
                </Field>
              </div>
            ) : null}
            {error ? (
              <ErrorState inline title="The plan couldn't be made" line={error} />
            ) : plan === null ? (
              <PaneLoading label="Making the plan" inline />
            ) : plan.moves.length === 0 ? (
              <EmptyState inline title="Nothing to move" line="Everything is already in place." />
            ) : (
              <RowGroupSection
                title={`${countText(plan.moves.length, "file")} to move`}
                description={planText(plan, ask.kind)}
              >
                {plan.moves.slice(0, SHOWN).map((move) => (
                  <ListRow
                    key={move.from}
                    label={move.name}
                    description={
                      move.replace
                        ? `Replaces the one in ${nameOf(move.to)}`
                        : `Into ${nameOf(move.to)}`
                    }
                  />
                ))}
              </RowGroupSection>
            )}
          </RowGroupStack>
        </DialogBody>
        {refusal ? <FieldError message={refusal} /> : null}
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !plan || plan.moves.length === 0}
            onClick={() => void apply()}
          >
            {ask.kind === "organize" ? "Organize" : ask.kind === "flatten" ? "Flatten" : "Merge"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
