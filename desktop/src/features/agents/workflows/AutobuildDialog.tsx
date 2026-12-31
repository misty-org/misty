import { useEffect, useState } from "react";
import { CheckCircle2, Circle, Play, Plus, Trash2, XCircle } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  IconButton,
  Input,
  RowTools,
  Surface,
  Text,
  Textarea,
  cn,
} from "@misty-ui/desktop";
import {
  buildAutobuildLoopPrompt,
  useAutobuildStore,
  type AutobuildRun,
  type CriterionStatus,
  type RubricCriterion,
} from "./autobuildStore";

export function AutobuildDialog({
  open,
  conversationId,
  spaceId,
  initialGoal = "",
  onLaunch,
  onClose,
}: {
  open: boolean;
  conversationId: string;
  spaceId?: string | null;
  initialGoal?: string;
  onLaunch(prompt: string): void;
  onClose(): void;
}) {
  const existing = useAutobuildStore((state) => state.runsByConversation[conversationId]);
  const saveRun = useAutobuildStore((state) => state.saveRun);
  const recordIteration = useAutobuildStore((state) => state.recordIteration);

  const [title, setTitle] = useState("");
  const [spec, setSpec] = useState("");
  const [maxIterations, setMaxIterations] = useState(4);
  const [criteria, setCriteria] = useState<RubricCriterion[]>([]);
  const [newCriterion, setNewCriterion] = useState("");

  useEffect(() => {
    if (!open) return;
    if (existing) {
      setTitle(existing.title);
      setSpec(existing.spec);
      setMaxIterations(existing.maxIterations);
      setCriteria(existing.criteria);
    } else {
      setTitle(initialGoal ? initialGoal.slice(0, 64) : "Autobuild rubric");
      setSpec(initialGoal);
      setMaxIterations(4);
      setCriteria([
        {
          id: "c1",
          label: "Implements all requested functionality end-to-end with no stubs",
          status: "pending",
        },
        {
          id: "c2",
          label: "Handles edge cases and displays clear error messages",
          status: "pending",
        },
        { id: "c3", label: "Builds cleanly with zero type or compile errors", status: "pending" },
      ]);
    }
  }, [existing, initialGoal, open]);

  const addCriterion = () => {
    const label = newCriterion.trim();
    if (!label) return;
    setCriteria((prev) => [
      ...prev,
      { id: `c_${crypto.randomUUID().slice(0, 8)}`, label, status: "pending" },
    ]);
    setNewCriterion("");
  };

  const cycleStatus = (id: string) => {
    const order: CriterionStatus[] = ["pending", "pass", "fail"];
    setCriteria((prev) =>
      prev.map((item) => {
        if (item.id !== id) return item;
        const next = order[(order.indexOf(item.status) + 1) % order.length]!;
        return { ...item, status: next };
      }),
    );
  };

  const persistCurrent = (): AutobuildRun => {
    const run: AutobuildRun = {
      id: existing?.id ?? `ab_${crypto.randomUUID().slice(0, 8)}`,
      conversationId,
      title: title.trim() || "Autobuild rubric",
      spec,
      maxIterations: Math.max(1, Math.min(10, maxIterations)),
      criteria: criteria.length
        ? criteria
        : [{ id: "c1", label: "Meets the specification", status: "pending" }],
      iterations: existing?.iterations ?? [],
      updatedAt: new Date().toISOString(),
    };
    saveRun(run);
    return run;
  };

  const launch = () => {
    const run = persistCurrent();
    recordIteration(conversationId, `Dispatched iteration ${run.iterations.length + 1}`);
    const prompt = buildAutobuildLoopPrompt(run, spaceId);
    onLaunch(prompt);
    onClose();
  };

  const passedCount = criteria.filter((c) => c.status === "pass").length;

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent className="max-w-2xl">
        <DialogHeader>
          <DialogTitle>Autobuild — Build, Grade & Repeat</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="grid grid-cols-1 gap-2 sm:grid-cols-4">
            <div className="sm:col-span-3">
              <Text as="label" size="caption" tone="muted" className="mb-1 block">
                Title
              </Text>
              <Input
                aria-label="Autobuild title"
                value={title}
                onChange={(event) => setTitle(event.target.value)}
              />
            </div>
            <div>
              <Text as="label" size="caption" tone="muted" className="mb-1 block">
                Max rounds
              </Text>
              <Input
                aria-label="Max iterations"
                type="number"
                min={1}
                max={10}
                value={String(maxIterations)}
                onChange={(event) => setMaxIterations(Number(event.target.value) || 4)}
              />
            </div>
          </div>

          <div>
            <Text as="label" size="caption" tone="muted" className="mb-1 block">
              Specification / Goal
            </Text>
            <Textarea
              rows={3}
              aria-label="Specification"
              placeholder="Describe what to build and verify…"
              value={spec}
              onChange={(event) => setSpec(event.target.value)}
            />
          </div>

          <div className="flex flex-col gap-1.5">
            <div className="flex items-center justify-between">
              <Text size="caption" weight="medium" tone="muted">
                Rubric criteria ({passedCount}/{criteria.length} passing)
              </Text>
              <Text size="caption" tone="muted">
                Click status icon to cycle Pending / Pass / Fail
              </Text>
            </div>
            <div className="flex max-h-48 flex-col gap-1 overflow-y-auto">
              {criteria.map((criterion) => (
                <Surface
                  key={criterion.id}
                  tone="card"
                  edge="hairline"
                  radius="md"
                  className="flex items-center gap-2 px-2.5 py-1.5"
                >
                  <RowTools>
                    <IconButton
                      label={`Toggle status (${criterion.status})`}
                      onClick={() => cycleStatus(criterion.id)}
                    >
                      {criterion.status === "pass" ? (
                        <CheckCircle2 className="text-tone-green" />
                      ) : criterion.status === "fail" ? (
                        <XCircle className="text-tone-red" />
                      ) : (
                        <Circle />
                      )}
                    </IconButton>
                  </RowTools>
                  <Text
                    size="meta"
                    tone={criterion.status === "pass" ? "muted" : undefined}
                    className={cn("min-w-0 flex-1", criterion.status === "pass" && "line-through")}
                  >
                    {criterion.label}
                  </Text>
                  <IconButton
                    size="sm"
                    label="Remove criterion"
                    onClick={() => setCriteria((prev) => prev.filter((c) => c.id !== criterion.id))}
                  >
                    <Trash2 />
                  </IconButton>
                </Surface>
              ))}
            </div>
            <div className="flex items-center gap-1.5 pt-1">
              <Input
                aria-label="New rubric criterion"
                placeholder="Add a pass/fail grading criterion…"
                className="flex-1"
                value={newCriterion}
                onChange={(event) => setNewCriterion(event.target.value)}
                onKeyDown={(event) => {
                  if (event.key === "Enter") {
                    event.preventDefault();
                    addCriterion();
                  }
                }}
              />
              <Button variant="secondary" size="sm" icon={Plus} onClick={addCriterion}>
                Add
              </Button>
            </div>
          </div>

          {existing?.iterations.length ? (
            <Surface tone="none" edge="strong" radius="md" className="p-2">
              <Text size="caption" weight="medium" tone="muted" className="mb-1 block">
                Iteration history
              </Text>
              <div className="flex flex-col gap-0.5">
                {existing.iterations.slice(-4).map((iter) => (
                  <Text key={iter.round} size="caption" tone="muted">
                    Round {iter.round}: {iter.passed}/{iter.total} passed — {iter.summary}
                  </Text>
                ))}
              </div>
            </Surface>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button
            variant="secondary"
            onClick={() => {
              persistCurrent();
              onClose();
            }}
          >
            Save rubric
          </Button>
          <Button icon={Play} onClick={launch}>
            Run builder & evaluator loop
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
