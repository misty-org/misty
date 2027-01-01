import { useEffect, useRef, useState } from "react";
import { Bug, Copy, ExternalLink, ImagePlus, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  FileInput,
  IconButton,
  Input,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { create } from "zustand";
import { invoke } from "@api/native/invoke";
import { openSystemExternalLink } from "@shared/platform/openExternalLink";
import { hasTauriInternals } from "@shared/platform/tauri";

interface ReportStore {
  open: boolean;
  setOpen(open: boolean): void;
}

const useReportStore = create<ReportStore>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function openReportProblemDialog() {
  useReportStore.getState().setOpen(true);
}

type Category = "bug" | "performance" | "crash" | "ui" | "other";

function makeReportId(): string {
  const now = new Date();
  const ymd = `${now.getFullYear()}${String(now.getMonth() + 1).padStart(2, "0")}${String(now.getDate()).padStart(2, "0")}`;
  const rand = Math.random().toString(36).slice(2, 6).toUpperCase();
  return `MST-${ymd}-${rand}`;
}

function sanitizeLogs(lines: readonly string[]): string {
  return (
    lines
      .join("\n")
      // Scrub JWTs (header.payload.signature)
      .replace(/\beyJ[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\.[A-Za-z0-9_-]{8,}\b/g, "[REDACTED_JWT]")
      // Scrub sensitive HTTP headers
      .replace(
        /\b((?:proxy-)?authorization|set-cookie|cookie|x-api-key|x-auth-token|api-key)\s*:\s*[^\r\n"]+/gi,
        "$1: [REDACTED]",
      )
      // Scrub API keys, OAuth/PAT/Slack/Google/GitLab/Bearer tokens
      .replace(
        /\b(?:sk-[A-Za-z0-9_-]{12,}|gh[pousr]_[A-Za-z0-9]{12,}|github_pat_[A-Za-z0-9_]{20,}|AIza[0-9A-Za-z_-]{20,}|glpat-[A-Za-z0-9_-]{12,}|xox[bpasr]-[A-Za-z0-9-]{10,}|(?:Bearer|Basic)\s+[A-Za-z0-9._~+/=-]{8,})\b/gi,
        "[REDACTED]",
      )
      // Scrub user home directory paths (macOS, Linux, Windows)
      .replace(/\/Users\/[^/\s"'`<>|]+/g, "/Users/[user]")
      .replace(/\/home\/[^/\s"'`<>|]+/g, "/home/[user]")
      .replace(/\b[A-Za-z]:[\\/]Users[\\/][^\\/\s"'`<>|]+/gi, "[HOME]")
      // Scrub email addresses
      .replace(/[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}/g, "[email]")
  );
}

export function ReportProblemDialog() {
  const open = useReportStore((s) => s.open);
  const setOpen = useReportStore((s) => s.setOpen);
  const [reportId, setReportId] = useState(makeReportId);
  const [category, setCategory] = useState<Category>("bug");
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [includeLogs, setIncludeLogs] = useState(true);
  const [logTail, setLogTail] = useState("");
  const [screenshots, setScreenshots] = useState<Array<{ name: string; dataUrl: string }>>([]);
  const fileRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (!open) return;
    setReportId(makeReportId());
    if (!hasTauriInternals()) return;
    void invoke<{ lines: string[] }>("app_read_log_tail", { lines: 100 })
      .then((res) => setLogTail(sanitizeLogs(res.lines ?? [])))
      .catch(() => setLogTail(""));
  }, [open]);

  if (!open) return null;

  const addScreenshots = (files: FileList | null) => {
    if (!files) return;
    for (const file of Array.from(files).slice(0, 4)) {
      const reader = new FileReader();
      reader.onload = () => {
        if (typeof reader.result === "string") {
          setScreenshots((prev) =>
            [...prev, { name: file.name, dataUrl: reader.result as string }].slice(0, 4),
          );
        }
      };
      reader.readAsDataURL(file);
    }
  };

  const buildMarkdownBody = () => {
    const parts = [
      `Report ID: \`${reportId}\``,
      `Category: ${category}`,
      `Platform: ${navigator.platform || "Desktop"}`,
      "",
      "### Description",
      description.trim() || "(Describe what happened and how to reproduce it.)",
    ];
    if (screenshots.length > 0) {
      parts.push(
        "",
        `### Attached screenshots (${screenshots.length})`,
        ...screenshots.map((s) => `- ${s.name} (drag & drop from your saved report or clipboard)`),
      );
    }
    if (includeLogs && logTail.trim()) {
      parts.push(
        "",
        "### Sanitized log tail (last 100 lines)",
        "```text",
        logTail.slice(-3000),
        "```",
      );
    }
    return parts.join("\n");
  };

  const handleCopyReport = async () => {
    await navigator.clipboard?.writeText(
      `# ${title.trim() || "Misty problem report"}\n\n${buildMarkdownBody()}`,
    );
    notify({ message: `Copied problem report (${reportId}) to clipboard.` });
  };

  const handleOpenGitHubDraft = async () => {
    const issueTitle = `[${category}] ${title.trim() || "Problem report"} (${reportId})`;
    const body = buildMarkdownBody();
    const url = `https://github.com/misty-org/misty/issues/new?title=${encodeURIComponent(issueTitle)}&body=${encodeURIComponent(body.slice(0, 4500))}`;
    await openSystemExternalLink(url);
    notify({ message: `Opened GitHub issue draft (${reportId}).` });
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && setOpen(false)}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <Bug className="text-tone-amber" aria-hidden="true" />
            <DialogTitle>Report a problem</DialogTitle>
            <Badge>{reportId}</Badge>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3.5">
          <ChoiceGroup<Category>
            label="Problem category"
            size="sm"
            value={category}
            onChange={setCategory}
            options={[
              { value: "bug", label: "Bug" },
              { value: "performance", label: "Performance" },
              { value: "crash", label: "Crash" },
              { value: "ui", label: "UI" },
              { value: "other", label: "Other" },
            ]}
          />
          <Field label="Summary">
            <Input
              placeholder="Short summary of what went wrong"
              value={title}
              onChange={(e) => setTitle(e.target.value)}
            />
          </Field>
          <Field label="What happened?">
            <Textarea
              rows={5}
              placeholder="Steps to reproduce, what you expected, and what happened instead…"
              value={description}
              onChange={(e) => setDescription(e.target.value)}
            />
          </Field>

          <div className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--workbench-divider)] px-3 py-2">
            <div className="min-w-0">
              <Text size="caption" weight="medium">
                Include sanitized log tail (last 100 lines)
              </Text>
              <Text size="micro" tone="muted" wrap>
                API keys, tokens, and email addresses are automatically scrubbed.
              </Text>
            </div>
            <Switch checked={includeLogs} onCheckedChange={setIncludeLogs} />
          </div>

          <div className="flex flex-col gap-2">
            <div className="flex items-center justify-between">
              <Text size="caption" weight="medium">
                Screenshots ({screenshots.length}/4)
              </Text>
              <div>
                <FileInput
                  ref={fileRef}
                  accept="image/*"
                  multiple
                  onChange={(e) => {
                    addScreenshots(e.target.files);
                    e.target.value = "";
                  }}
                />
                <Button
                  size="sm"
                  variant="secondary"
                  icon={ImagePlus}
                  onClick={() => fileRef.current?.click()}
                >
                  Attach screenshot
                </Button>
              </div>
            </div>
            {screenshots.length > 0 ? (
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
                {screenshots.map((shot, idx) => (
                  <div
                    key={`${shot.name}-${idx}`}
                    className="relative overflow-hidden rounded-[var(--radius-sm)] border border-[var(--workbench-divider)]"
                  >
                    <img src={shot.dataUrl} alt={shot.name} className="h-20 w-full object-cover" />
                    <IconButton
                      label={`Remove ${shot.name}`}
                      size="sm"
                      variant="overlay"
                      onClick={() => setScreenshots((prev) => prev.filter((_, i) => i !== idx))}
                      className="absolute top-1 right-1"
                    >
                      <Trash2 />
                    </IconButton>
                  </div>
                ))}
              </div>
            ) : null}
          </div>
        </DialogBody>
        <DialogFooter
          start={
            <Button
              size="sm"
              variant="secondary"
              icon={Copy}
              onClick={() => void handleCopyReport()}
            >
              Copy report
            </Button>
          }
        >
          <Button variant="quiet" onClick={() => setOpen(false)}>
            Cancel
          </Button>
          <Button
            variant="primary"
            icon={ExternalLink}
            onClick={() => void handleOpenGitHubDraft()}
          >
            Open GitHub draft
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
