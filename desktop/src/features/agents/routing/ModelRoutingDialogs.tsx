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
  Field,
  FieldError,
  Input,
  OptionSelect,
  type SelectOption,
} from "@misty-ui/desktop";
import type { EngineModel } from "@misty/agent-kit/engines/engineModels";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { matchingModelsForEntry } from "./modelRoutingEngine";
import {
  addRoutingTier,
  addTierEntry,
  renameRoutingTier,
  type RoutingEntryKind,
} from "./modelRoutingStore";

const ENTRY_KIND_OPTIONS: readonly { value: RoutingEntryKind; label: string }[] = [
  { value: "model", label: "One model" },
  { value: "pattern", label: "Pattern" },
];

const EFFORT_OPTIONS = [
  { value: "", label: "Default effort" },
  { value: "low", label: "Low" },
  { value: "medium", label: "Medium" },
  { value: "high", label: "High" },
  { value: "xhigh", label: "Extra high" },
];

export type TierDialogState =
  | { mode: "create" }
  | { mode: "rename"; tierId: string; currentName: string }
  | null;

export function TierNameDialog({
  dialog,
  onClose,
}: {
  dialog: TierDialogState;
  onClose: () => void;
}) {
  const [name, setName] = useState("");

  useEffect(() => {
    if (!dialog) return;
    setName(dialog.mode === "rename" ? dialog.currentName : "");
  }, [dialog]);

  const submit = () => {
    const trimmed = name.trim();
    if (!trimmed || !dialog) return;
    if (dialog.mode === "create") addRoutingTier(trimmed);
    else renameRoutingTier(dialog.tierId, trimmed);
    onClose();
  };

  return (
    <Dialog open={Boolean(dialog)} onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{dialog?.mode === "rename" ? "Rename tier" : "New tier"}</DialogTitle>
          <DialogDescription>
            Group models you are happy to substitute for one another.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <Field label="Tier name">
            <Input
              value={name}
              placeholder="For example, Frontier or Local"
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") submit();
              }}
            />
          </Field>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={!name.trim()} onClick={submit}>
            {dialog?.mode === "rename" ? "Save" : "Create"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}

export function AddTierEntryDialog({
  tierId,
  defaultEngine,
  engineOptions,
  modelsByEngine,
  onClose,
}: {
  tierId: string | null;
  defaultEngine: string;
  engineOptions: readonly SelectOption[];
  modelsByEngine: Record<string, EngineModel[]>;
  onClose: () => void;
}) {
  const [engine, setEngine] = useState(defaultEngine);
  const [kind, setKind] = useState<RoutingEntryKind>("model");
  const [modelId, setModelId] = useState("");
  const [pattern, setPattern] = useState("*sonnet*");
  const [effort, setEffort] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (!tierId) return;
    const list = modelsByEngine[defaultEngine] ?? [];
    setEngine(defaultEngine);
    setKind(list.length > 0 ? "model" : "pattern");
    setModelId(list[0]?.id ?? "");
    setPattern("*");
    setEffort("");
    setError("");
  }, [defaultEngine, modelsByEngine, tierId]);

  const modelsForEngine = useMemo(() => modelsByEngine[engine] ?? [], [engine, modelsByEngine]);

  const patternMatches = useMemo(() => {
    if (kind !== "pattern" || !pattern.trim()) return [];
    return matchingModelsForEntry(
      { engine, model: pattern.trim(), kind: "pattern" },
      modelsByEngine,
    );
  }, [engine, kind, modelsByEngine, pattern]);

  const submit = () => {
    if (!tierId) return;
    const rawValue = kind === "pattern" ? pattern.trim() : modelId.trim();
    if (!rawValue) {
      setError(
        kind === "pattern"
          ? "Enter a wildcard pattern such as *sonnet*."
          : "Pick or type a model ID.",
      );
      return;
    }
    const matched = modelsForEngine.find((m) => m.id === rawValue);
    addTierEntry(tierId, {
      engine,
      model: rawValue,
      kind,
      effort,
      label:
        kind === "model"
          ? matched?.runs || matched?.label || rawValue
          : `${engineName(engine)} (${rawValue})`,
    });
    onClose();
  };

  return (
    <Dialog open={Boolean(tierId)} onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>Add model to tier</DialogTitle>
          <DialogDescription>
            Pick one model or use a wildcard pattern with * to match a family of models.
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <div className="grid gap-3">
            <Field label="Engine">
              <OptionSelect
                aria-label="Engine"
                value={engine}
                options={engineOptions}
                onValueChange={(next) => {
                  setEngine(next);
                  const list = modelsByEngine[next] ?? [];
                  setModelId(list[0]?.id ?? "");
                  setError("");
                }}
              />
            </Field>

            <Field label="Match type">
              <ChoiceGroup
                label="Match type"
                value={kind}
                options={ENTRY_KIND_OPTIONS}
                onChange={(next) => {
                  setKind(next);
                  setError("");
                }}
              />
            </Field>

            {kind === "model" ? (
              modelsForEngine.length > 0 ? (
                <Field label="Model">
                  <OptionSelect
                    aria-label="Model"
                    value={modelId}
                    options={modelsForEngine.map((model) => ({
                      value: model.id,
                      label: model.runs || model.label || model.id,
                    }))}
                    placeholder="Select a model"
                    onValueChange={(next) => {
                      setModelId(next);
                      setError("");
                    }}
                  />
                </Field>
              ) : (
                <Field label="Model ID">
                  <Input
                    value={modelId}
                    placeholder="For example, claude-sonnet-4-6"
                    onChange={(event) => {
                      setModelId(event.target.value);
                      setError("");
                    }}
                  />
                </Field>
              )
            ) : (
              <Field
                label="Pattern"
                hint={
                  modelsForEngine.length > 0
                    ? patternMatches.length === 1
                      ? "Matches 1 installed model."
                      : `Matches ${patternMatches.length} installed models.`
                    : "Use * to match any characters, such as *opus*."
                }
              >
                <Input
                  value={pattern}
                  placeholder="*sonnet*"
                  onChange={(event) => {
                    setPattern(event.target.value);
                    setError("");
                  }}
                />
              </Field>
            )}

            <Field label="Reasoning effort">
              <OptionSelect
                aria-label="Reasoning effort"
                value={effort}
                options={EFFORT_OPTIONS}
                onValueChange={setEffort}
              />
            </Field>

            <FieldError message={error || undefined} />
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" onClick={submit}>
            Add
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
