import { useMemo, useState } from "react";
import { FolderOpen } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  PaneLoading,
  RowGroup,
  SettingsRow,
  Text,
  Textarea,
} from "@misty-ui/desktop";
import { pickPaths } from "@/shared/lib/filePick";
import { errorText } from "@/shared/lib/format";
import { skillSlugOf, type ImportSkillsResult, type ManagedSkillRecord } from "./skillManagement";

type AddSkillMode = "import" | "write";

const modeOptions: { value: AddSkillMode; label: string }[] = [
  { value: "import", label: "Import" },
  { value: "write", label: "Write new" },
];

function isLocalPathInput(raw: string): boolean {
  const trimmed = raw.trim();
  return (
    trimmed.startsWith("/") ||
    trimmed.startsWith("~") ||
    trimmed.startsWith("./") ||
    trimmed.startsWith("../") ||
    /^[A-Za-z]:[\\/]/.test(trimmed)
  );
}

export function AddSkillDialog({
  onImportLocal,
  onImportNpx,
  onCreateSkill,
  onClose,
}: {
  onImportLocal(params: {
    folderPath: string;
    selectedSlugs?: string[];
    previewOnly?: boolean;
  }): Promise<ImportSkillsResult>;
  onImportNpx(params: {
    source: string;
    selectedSlugs?: string[];
    previewOnly?: boolean;
  }): Promise<ImportSkillsResult>;
  onCreateSkill(input: {
    name: string;
    description: string;
    instructions: string;
  }): Promise<ManagedSkillRecord>;
  onClose: () => void;
}) {
  const [mode, setMode] = useState<AddSkillMode>("import");
  const [source, setSource] = useState("");
  const [busy, setBusy] = useState(false);
  const [busyLabel, setBusyLabel] = useState("Scanning skills");
  const [error, setError] = useState<string | null>(null);
  const [preview, setPreview] = useState<ImportSkillsResult | null>(null);
  const [selectedSlugs, setSelectedSlugs] = useState<string[]>([]);

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [instructions, setInstructions] = useState("");

  const previewSlug = useMemo(() => (name.trim() ? skillSlugOf(name) : "my-skill"), [name]);

  const safeSelectedSlugs = useMemo(() => {
    if (!preview) return [];
    const safeSet = new Set(
      preview.candidates
        .filter((candidate) => !candidate.blocked)
        .map((candidate) => candidate.slug),
    );
    return selectedSlugs.filter((slug) => safeSet.has(slug));
  }, [preview, selectedSlugs]);

  const runPreview = async (rawSource: string) => {
    const trimmed = rawSource.trim();
    if (!trimmed) return;
    const local = isLocalPathInput(trimmed);
    setBusy(true);
    setBusyLabel(local ? "Scanning local folder" : "Fetching skills package");
    setError(null);
    setPreview(null);
    try {
      const result = local
        ? await onImportLocal({ folderPath: trimmed, previewOnly: true })
        : await onImportNpx({ source: trimmed, previewOnly: true });
      setPreview(result);
      setSelectedSlugs(
        result.candidates
          .filter((candidate) => !candidate.blocked)
          .map((candidate) => candidate.slug),
      );
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleBrowse = async () => {
    setError(null);
    try {
      const paths = await pickPaths({ folders: true, title: "Choose skills folder" });
      const picked = paths[0];
      if (!picked) return;
      setSource(picked);
      await runPreview(picked);
    } catch (cause) {
      setError(errorText(cause));
    }
  };

  const handleImport = async () => {
    if (!preview || safeSelectedSlugs.length === 0) return;
    setBusy(true);
    setBusyLabel("Importing skills");
    setError(null);
    try {
      const local = preview.sourceKind === "local";
      const result = local
        ? await onImportLocal({
            folderPath: preview.source,
            selectedSlugs: safeSelectedSlugs,
            previewOnly: false,
          })
        : await onImportNpx({
            source: preview.source,
            selectedSlugs: safeSelectedSlugs,
            previewOnly: false,
          });
      if (result.imported.length > 0) {
        onClose();
      }
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const handleCreate = async () => {
    const trimmedName = name.trim();
    const trimmedInstructions = instructions.trim();
    if (!trimmedName || !trimmedInstructions) return;
    setBusy(true);
    setBusyLabel("Saving skill");
    setError(null);
    try {
      await onCreateSkill({
        name: trimmedName,
        description: description.trim(),
        instructions: trimmedInstructions,
      });
      onClose();
    } catch (cause) {
      setError(errorText(cause));
    } finally {
      setBusy(false);
    }
  };

  const toggleCandidate = (slug: string, checked: boolean) => {
    setSelectedSlugs((prev) =>
      checked ? [...new Set([...prev, slug])] : prev.filter((item) => item !== slug),
    );
  };

  return (
    <Dialog open onOpenChange={(open) => !open && !busy && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Add skill</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <ChoiceGroup<AddSkillMode>
            label="How to add a skill"
            track="bare"
            value={mode}
            onChange={(next) => {
              setMode(next);
              setError(null);
            }}
            options={modeOptions}
          />

          {mode === "import" ? (
            <div className="flex flex-col gap-3">
              <Text size="meta" tone="muted" wrap>
                Paste an npx skills command, package name, skills.sh link, GitHub repo, or choose a
                local folder with SKILL.md files.
              </Text>

              <form
                className="flex items-center gap-2"
                onSubmit={(event) => {
                  event.preventDefault();
                  void runPreview(source);
                }}
              >
                <Input
                  value={source}
                  onChange={(event) => {
                    setSource(event.target.value);
                    if (preview) setPreview(null);
                    if (error) setError(null);
                  }}
                  placeholder="npx skills add owner/repo or /path/to/skills"
                  aria-label="Skill source"
                  disabled={busy}
                  className="min-w-48 flex-1"
                />
                <Button
                  type="button"
                  variant="secondary"
                  icon={FolderOpen}
                  disabled={busy}
                  onClick={() => void handleBrowse()}
                >
                  Browse folder
                </Button>
                <Button type="submit" variant="secondary" disabled={busy || !source.trim()}>
                  Scan
                </Button>
              </form>

              {busy ? <PaneLoading label={busyLabel} inline /> : null}

              {error ? (
                <Text size="meta" tone="danger" role="alert" wrap>
                  {error}
                </Text>
              ) : null}

              {preview ? (
                preview.candidates.length === 0 ? (
                  <Text size="meta" tone="muted" wrap>
                    No SKILL.md files were found in that source.
                  </Text>
                ) : (
                  <div className="flex flex-col gap-2">
                    <Text size="meta" tone="muted" wrap>
                      {`${preview.candidates.length} skill${preview.candidates.length === 1 ? "" : "s"} found. Pick the ones to import into Misty.`}
                    </Text>
                    <RowGroup aria-label="Skills found">
                      {preview.candidates.map((candidate) => {
                        const checked =
                          selectedSlugs.includes(candidate.slug) && !candidate.blocked;
                        const detail = [
                          candidate.description,
                          candidate.relativePath,
                          ...candidate.findings,
                        ]
                          .filter(Boolean)
                          .join(" — ");
                        return (
                          <SettingsRow
                            key={candidate.slug}
                            leading={
                              <Checkbox
                                checked={checked}
                                disabled={busy || candidate.blocked}
                                aria-label={`Select ${candidate.name}`}
                                onCheckedChange={(next) =>
                                  toggleCandidate(candidate.slug, next === true)
                                }
                              />
                            }
                            label={candidate.name}
                            description={detail || undefined}
                            compact
                          >
                            {candidate.blocked ? (
                              <Badge tone="red">Blocked</Badge>
                            ) : candidate.alreadyExists ? (
                              <Badge tone="amber">Replaces existing</Badge>
                            ) : (
                              <Badge tone="green">Safe</Badge>
                            )}
                          </SettingsRow>
                        );
                      })}
                    </RowGroup>
                  </div>
                )
              ) : null}
            </div>
          ) : (
            <div className="flex flex-col gap-3">
              <Field label="Name" hint={`Saved to ~/.misty/shared/skills/${previewSlug}/SKILL.md`}>
                <Input
                  value={name}
                  onChange={(event) => {
                    setName(event.target.value);
                    if (error) setError(null);
                  }}
                  placeholder="review-pr"
                  disabled={busy}
                />
              </Field>

              <Field wide label="Description">
                <Input
                  value={description}
                  onChange={(event) => setDescription(event.target.value)}
                  placeholder="Short summary of when the agent should use this skill"
                  disabled={busy}
                />
              </Field>

              <Field label="Instructions">
                <Textarea
                  value={instructions}
                  onChange={(event) => {
                    setInstructions(event.target.value);
                    if (error) setError(null);
                  }}
                  rows={10}
                  placeholder="Write the instructions the agent should follow when this skill is active."
                  disabled={busy}
                />
              </Field>

              {busy ? <PaneLoading label={busyLabel} inline /> : null}

              {error ? (
                <Text size="meta" tone="danger" role="alert" wrap>
                  {error}
                </Text>
              ) : null}
            </div>
          )}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          {mode === "import" ? (
            preview ? (
              <Button
                variant="primary"
                disabled={busy || safeSelectedSlugs.length === 0}
                onClick={() => void handleImport()}
              >
                {safeSelectedSlugs.length > 1
                  ? `Import ${safeSelectedSlugs.length} skills`
                  : "Import"}
              </Button>
            ) : (
              <Button
                variant="primary"
                disabled={busy || !source.trim()}
                onClick={() => void runPreview(source)}
              >
                Scan
              </Button>
            )
          ) : (
            <Button
              variant="primary"
              disabled={busy || !name.trim() || !instructions.trim()}
              onClick={() => void handleCreate()}
            >
              Create
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
