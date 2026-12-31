import { useRef, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  OptionSelect,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { workDraftPort, type WorkDraftPortTarget } from "@/shared/lib/workDraftPort";
import { readLastDraftTarget, rememberLastDraftTarget } from "./workDraftPreference";

type DraftTarget = WorkDraftPortTarget;

function normalizePath(raw?: string): string {
  if (!raw) return "";
  const trimmed = raw.trim();
  if (!trimmed || trimmed === "/" || /^[A-Za-z]:[\\/]?$/.test(trimmed)) return trimmed;
  return trimmed.replace(/[\\/]+$/, "");
}

function folderBasename(raw?: string): string {
  const clean = normalizePath(raw);
  const parts = clean.split(/[\\/]/).filter(Boolean);
  return (parts[parts.length - 1] ?? "").toLowerCase();
}

function targetMatchScore(
  target: DraftTarget,
  hint: { checkout?: string; repoLabel?: string; branch?: string },
): number {
  const wantCheckout = normalizePath(hint.checkout);
  const wantRepo = hint.repoLabel?.split("/").filter(Boolean).pop()?.toLowerCase() ?? "";
  const wantBranch = hint.branch?.trim() ?? "";

  const targetFolder = normalizePath(target.folderPath);
  const targetCheckout = normalizePath(target.checkoutPath);
  const checkoutMatches = Boolean(
    wantCheckout &&
    (targetCheckout === wantCheckout ||
      targetFolder === wantCheckout ||
      (targetCheckout && targetCheckout.startsWith(`${wantCheckout}/`)) ||
      (targetFolder && wantCheckout.startsWith(`${targetFolder}/`))),
  );
  const repoMatches = Boolean(
    wantRepo &&
    ((targetFolder && folderBasename(targetFolder) === wantRepo) ||
      (targetCheckout && folderBasename(targetCheckout) === wantRepo)),
  );
  const branchMatches = Boolean(wantBranch && target.branch && target.branch === wantBranch);

  if (branchMatches && (checkoutMatches || repoMatches)) return 5;
  if (target.kind === "thread" && checkoutMatches) return 4;
  if (target.kind === "new-thread" && checkoutMatches) return 3;
  if (target.kind === "thread" && !wantCheckout && repoMatches) return 2;
  if (target.kind === "new-thread" && !wantCheckout && repoMatches) return 1;
  return 0;
}

/** Reviews a prompt, then puts it unsent in a Build thread the person picks. */
export function WorkDraftDialog({
  spaceId,
  title,
  prompt,
  notice,
  checkout,
  repoLabel,
  branch,
  mode = "send",
  checkOwner,
  beforeOpen,
  onOpened,
  onClose,
}: {
  spaceId: string;
  title: string;
  prompt: string;
  notice?: string;
  checkout?: string;
  repoLabel?: string;
  branch?: string;
  /** "send" opens the thread's composer; "quote" appends without leaving the current page. */
  mode?: "send" | "quote";
  checkOwner?(): void;
  beforeOpen?(): Promise<void>;
  onOpened?(): void;
  onClose(): void;
}) {
  const [text, setText] = useState(prompt);
  const [targets] = useState<DraftTarget[]>(() => {
    const raw = workDraftPort.maybe()?.targets() ?? [];
    if (!checkout && !repoLabel && !branch) return raw;
    return raw
      .map((item, index) => ({
        item,
        index,
        score: targetMatchScore(item, { checkout, repoLabel, branch }),
      }))
      .sort((a, b) => b.score - a.score || a.index - b.index)
      .map((entry) => entry.item);
  });
  const [choice, setChoice] = useState(() => {
    const last = spaceId ? readLastDraftTarget(spaceId) : undefined;
    if (last && targets.some((item) => item.id === last)) return last;
    if (targets.length === 1) return targets[0]?.id ?? "";
    if (checkout || repoLabel || branch) {
      const top = targets[0];
      if (top && targetMatchScore(top, { checkout, repoLabel, branch }) > 0) return top.id;
    }
    return "";
  });
  const [error, setError] = useState<string>();
  const [busy, setBusy] = useState(false);
  const submitting = useRef(false);
  const submit = async () => {
    if (submitting.current || !choice || !text.trim()) return;
    submitting.current = true;
    setBusy(true);
    setError(undefined);
    try {
      checkOwner?.();
      if (beforeOpen) {
        await beforeOpen();
        checkOwner?.();
      }
      const port = workDraftPort.maybe();
      if (!port) throw Error("No Build threads are available right now.");
      const trimmed = text.trim();
      const resolved =
        mode === "quote" && port.append ? port.append(choice, trimmed) : port.open(choice, trimmed);
      const picked = targets.find((item) => item.id === choice);
      const persistedId =
        typeof resolved === "string" && resolved
          ? resolved
          : picked?.kind === "new-thread" || choice.startsWith("new-build-thread:")
            ? ""
            : choice;
      if (spaceId && persistedId) rememberLastDraftTarget(spaceId, persistedId);
      if (mode === "quote" && port.append) {
        const route = port.route?.(persistedId || choice);
        const targetLabel = picked?.name ?? "Build thread";
        notify({
          message: `Added quote to ${targetLabel}.`,
          ...(route ? { action: { label: "Open", onSelect: () => requestOpenRoute(route) } } : {}),
        });
      }
      onOpened?.();
      onClose();
    } catch (cause) {
      submitting.current = false;
      setBusy(false);
      setError(cause instanceof Error ? cause.message : "Couldn’t open this draft.");
    }
  };
  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && !submitting.current) onClose();
      }}
    >
      <DialogContent size="md">
        <DialogHeader>
          <DialogTitle>{title}</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid min-w-0 gap-3">
          {notice && (
            <Text size="control" tone="muted" wrap>
              {notice}
            </Text>
          )}
          {targets.length ? (
            <Field label="Workspace">
              <OptionSelect
                aria-label="Workspace"
                value={choice}
                disabled={busy}
                placeholder="Choose a thread"
                onValueChange={(value) => {
                  setChoice(value);
                  setError(undefined);
                }}
                options={targets.map(({ id, name }) => ({ value: id, label: name }))}
              />
            </Field>
          ) : (
            <Text size="control" tone="muted" wrap>
              Add a folder in Build, then try again.
            </Text>
          )}
          <Field label="Draft">
            <Textarea
              aria-label="Draft"
              rows={6}
              value={text}
              disabled={busy}
              onChange={(event) => setText(event.target.value)}
            />
          </Field>
          <Text size="meta" tone="muted" wrap>
            {mode === "quote"
              ? "Added to the composer draft without leaving this page. Nothing is sent until you send it."
              : "Nothing is sent until you send it from Build."}
          </Text>
          {error && (
            <Text role="alert" tone="danger" size="control" wrap>
              {error}
            </Text>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={busy || !choice || !text.trim()}
            onClick={() => void submit()}
          >
            {mode === "quote" ? "Add quote" : "Open draft"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
