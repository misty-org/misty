import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { FolderPlus, RotateCcw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  ChoiceGroup,
  EmptyState,
  Field,
  FieldError,
  IconButton,
  ListRow,
  MenuItem,
  OptionSelect,
  RowTools,
  Text,
  Textarea,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import { readAPIAccountId } from "@/api/client/session";
import {
  DesktopSettingsRow as Row,
  DesktopSettingsSection as Section,
} from "@/features/settings/components/DesktopSettingsUI";
import {
  DEFAULT_MODEL_SELECTION_GUIDE,
  listKnownLocalGuideFolders,
  mergeModelSelectionGuides,
  normalizeGuideFolderPath,
  readRepoModelGuideFile,
  removeWorkspaceModelSelectionGuide,
  setGlobalModelSelectionGuide,
  setWorkspaceModelSelectionGuide,
  useModelSelectionGuideState,
} from "@/native/modelSelectionGuide";
import { pickPaths } from "@/shared/lib/filePick";
import { hasTauriInternals } from "@/shared/platform/tauri";

type EditorMode = "edit" | "preview";

interface FolderChoice {
  path: string;
  name: string;
}

const SAVE_DEBOUNCE_MS = 350;

function folderLabel(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] || path;
}

function previewSnippet(text: string): string {
  const line = text
    .split(/\r?\n/)
    .map((item) => item.trim())
    .find(Boolean);
  if (!line) return "";
  return line.length > 140 ? line.slice(0, 140) : line;
}

export function ModelSelectionGuideSection() {
  const guideState = useModelSelectionGuideState();
  const [globalDraft, setGlobalDraft] = useState(guideState.globalGuide);
  const [globalMode, setGlobalMode] = useState<EditorMode>("edit");
  const [knownFolders, setKnownFolders] = useState<FolderChoice[]>([]);
  const [selectedFolder, setSelectedFolder] = useState("");
  const [folderDraft, setFolderDraft] = useState("");
  const [repoGuideText, setRepoGuideText] = useState<string | null>(null);
  const [error, setError] = useState("");
  const globalTimerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const folderTimerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const { confirm, dialog: confirmDialog } = useConfirmDelete();

  const accountId = readAPIAccountId();

  useEffect(() => {
    setGlobalDraft(guideState.globalGuide);
  }, [guideState.globalGuide]);

  useEffect(() => {
    let active = true;
    void listKnownLocalGuideFolders(accountId).then((folders) => {
      if (active) setKnownFolders(folders);
    });
    return () => {
      active = false;
    };
  }, [accountId]);

  const folderOptions = useMemo(() => {
    const byPath = new Map<string, FolderChoice>();
    for (const folder of knownFolders) {
      byPath.set(folder.path, folder);
    }
    for (const path of Object.keys(guideState.workspaceGuides)) {
      if (!byPath.has(path)) {
        byPath.set(path, { path, name: folderLabel(path) });
      }
    }
    return [...byPath.values()].sort(
      (a, b) => a.name.localeCompare(b.name) || a.path.localeCompare(b.path),
    );
  }, [guideState.workspaceGuides, knownFolders]);

  useEffect(() => {
    if (selectedFolder) return;
    const savedKeys = Object.keys(guideState.workspaceGuides);
    if (savedKeys[0]) {
      setSelectedFolder(savedKeys[0]);
    } else if (folderOptions[0]) {
      setSelectedFolder(folderOptions[0].path);
    }
  }, [folderOptions, guideState.workspaceGuides, selectedFolder]);

  const savedFolderGuide = selectedFolder ? (guideState.workspaceGuides[selectedFolder] ?? "") : "";

  useEffect(() => {
    setFolderDraft(savedFolderGuide);
  }, [savedFolderGuide, selectedFolder]);

  useEffect(() => {
    if (!selectedFolder) {
      setRepoGuideText(null);
      return;
    }
    let active = true;
    void readRepoModelGuideFile(accountId, selectedFolder).then((text) => {
      if (active) setRepoGuideText(text);
    });
    return () => {
      active = false;
    };
  }, [accountId, selectedFolder]);

  useEffect(
    () => () => {
      clearTimeout(globalTimerRef.current);
      clearTimeout(folderTimerRef.current);
    },
    [],
  );

  const commitGlobal = useCallback((value: string) => {
    clearTimeout(globalTimerRef.current);
    try {
      setGlobalModelSelectionGuide(value);
      setError("");
    } catch (reason) {
      const msg = reason instanceof Error ? reason.message : String(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    }
  }, []);

  const handleGlobalChange = (next: string) => {
    setGlobalDraft(next);
    clearTimeout(globalTimerRef.current);
    globalTimerRef.current = setTimeout(() => commitGlobal(next), SAVE_DEBOUNCE_MS);
  };

  const commitFolder = useCallback((folder: string, value: string) => {
    clearTimeout(folderTimerRef.current);
    if (!folder) return;
    try {
      setWorkspaceModelSelectionGuide(folder, value);
      setError("");
    } catch (reason) {
      const msg = reason instanceof Error ? reason.message : String(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    }
  }, []);

  const handleFolderDraftChange = (next: string) => {
    setFolderDraft(next);
    clearTimeout(folderTimerRef.current);
    folderTimerRef.current = setTimeout(() => commitFolder(selectedFolder, next), SAVE_DEBOUNCE_MS);
  };

  const handleApplyStarter = async () => {
    if (globalDraft.trim() && globalDraft.trim() !== DEFAULT_MODEL_SELECTION_GUIDE) {
      await confirm({
        title: "Replace global model guide?",
        what: "Your current global model selection instructions will be replaced with the starter guide.",
        confirmLabel: "Replace",
        onConfirm: () => {
          setGlobalDraft(DEFAULT_MODEL_SELECTION_GUIDE);
          commitGlobal(DEFAULT_MODEL_SELECTION_GUIDE);
        },
      });
      return;
    }
    setGlobalDraft(DEFAULT_MODEL_SELECTION_GUIDE);
    commitGlobal(DEFAULT_MODEL_SELECTION_GUIDE);
  };

  const handleClearGlobal = async () => {
    if (!globalDraft.trim()) return;
    await confirm({
      title: "Clear global model guide?",
      what: "Agents will fall back to your default CLI and model settings unless a folder guide applies.",
      confirmLabel: "Clear",
      onConfirm: () => {
        setGlobalDraft("");
        commitGlobal("");
      },
    });
  };

  const handlePickFolder = async () => {
    if (!hasTauriInternals()) return;
    try {
      const [picked] = await pickPaths({ folders: true, title: "Choose a workspace folder" });
      if (!picked) return;
      const clean = normalizeGuideFolderPath(picked);
      if (!clean) return;
      setKnownFolders((prev) =>
        prev.some((entry) => entry.path === clean)
          ? prev
          : [...prev, { path: clean, name: folderLabel(clean) }],
      );
      setSelectedFolder(clean);
    } catch (reason) {
      notify({
        tone: "error",
        message: reason instanceof Error ? reason.message : String(reason),
      });
    }
  };

  const handleRemoveFolderOverride = async (folder: string) => {
    await confirm({
      title: `Remove guide for "${folderLabel(folder)}"?`,
      what: "This removes the per-folder override in Settings. Any .misty/model-guide.md file in the repository stays untouched.",
      confirmLabel: "Remove",
      onConfirm: () => {
        removeWorkspaceModelSelectionGuide(folder);
        if (selectedFolder === folder) setFolderDraft("");
      },
    });
  };

  const effectivePreview = useMemo(
    () =>
      mergeModelSelectionGuides({
        globalGuide: globalDraft,
        workspaceGuide: selectedFolder ? folderDraft : undefined,
        repoFileGuide: repoGuideText,
      }),
    [folderDraft, globalDraft, repoGuideText, selectedFolder],
  );

  const savedWorkspaceEntries = useMemo(
    () =>
      Object.entries(guideState.workspaceGuides)
        .filter(([, text]) => text.trim().length > 0)
        .sort(([a], [b]) => folderLabel(a).localeCompare(folderLabel(b))),
    [guideState.workspaceGuides],
  );

  const selectOptions = useMemo(
    () =>
      folderOptions.map((item) => ({
        value: item.path,
        label: item.name,
      })),
    [folderOptions],
  );

  return (
    <>
      <Section
        title="Model selection guide"
        description="Tell orchestrators and agents which CLI, model, and reasoning effort suit each kind of job. Workspace guides refine the global guide without replacing it."
      >
        <Row
          label="Global instructions"
          description="Applies across every repository and chat unless narrowed by a folder guide."
          stacked
        >
          <div className="grid w-full gap-3">
            <div className="flex items-center justify-between gap-2">
              <ChoiceGroup
                label="Guide editor mode"
                size="sm"
                value={globalMode}
                onChange={setGlobalMode}
                options={[
                  { value: "edit", label: "Edit" },
                  { value: "preview", label: "Effective preview" },
                ]}
              />
              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  variant="quiet"
                  onClick={() => void handleApplyStarter()}
                >
                  <RotateCcw />
                  Starter guide
                </Button>
                {globalDraft.trim() ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="quiet"
                    onClick={() => void handleClearGlobal()}
                  >
                    Clear
                  </Button>
                ) : null}
              </div>
            </div>

            {globalMode === "edit" ? (
              <Field
                label="Instructions for agents"
                hint="Plain text or Markdown. Changes save automatically on this device."
              >
                <Textarea
                  rows={6}
                  value={globalDraft}
                  placeholder={DEFAULT_MODEL_SELECTION_GUIDE}
                  onChange={(event) => handleGlobalChange(event.target.value)}
                  onBlur={() => commitGlobal(globalDraft)}
                />
              </Field>
            ) : effectivePreview.promptBlock ? (
              <div className="grid gap-1.5 py-1">
                <Text size="caption" tone="muted">
                  Combined instructions sent to agents
                  {selectedFolder ? ` in ${folderLabel(selectedFolder)}` : ""}
                </Text>
                <Text as="div" size="meta" wrap className="whitespace-pre-wrap">
                  {effectivePreview.promptBlock}
                </Text>
              </div>
            ) : (
              <EmptyState inline title="No model selection instructions yet" />
            )}

            <FieldError message={error || undefined} />
          </div>
        </Row>

        <Row
          label="Per-folder guide"
          description="Override or add rules for a specific repository or folder. You can also check a .misty/model-guide.md file into any repo."
          stacked
        >
          <div className="grid w-full gap-3">
            <div className="flex items-center gap-2">
              {selectOptions.length > 0 ? (
                <OptionSelect
                  aria-label="Workspace folder"
                  value={selectedFolder}
                  options={selectOptions}
                  placeholder="Select a folder"
                  onValueChange={(next) => {
                    commitFolder(selectedFolder, folderDraft);
                    setSelectedFolder(next);
                  }}
                />
              ) : null}
              {hasTauriInternals() ? (
                <Button
                  type="button"
                  size="md"
                  variant="secondary"
                  onClick={() => void handlePickFolder()}
                >
                  <FolderPlus />
                  Choose folder
                </Button>
              ) : null}
            </div>

            {selectedFolder ? (
              <div className="grid gap-2">
                <div className="flex items-center justify-between gap-2">
                  <Text size="caption" tone="muted">
                    {selectedFolder}
                  </Text>
                  <div className="flex items-center gap-1.5">
                    {repoGuideText ? <Badge tone="blue">.misty/model-guide.md</Badge> : null}
                    {savedFolderGuide ? (
                      <Button
                        type="button"
                        size="sm"
                        variant="quiet"
                        onClick={() => void handleRemoveFolderOverride(selectedFolder)}
                      >
                        Remove override
                      </Button>
                    ) : null}
                  </div>
                </div>

                {repoGuideText ? (
                  <div className="grid gap-1 py-1">
                    <Text size="caption" tone="muted">
                      Active repository file (.misty/model-guide.md, read first)
                    </Text>
                    <Text as="div" size="meta" tone="muted" wrap className="whitespace-pre-wrap">
                      {repoGuideText}
                    </Text>
                  </div>
                ) : null}

                <Field
                  label={`Additional instructions for ${folderLabel(selectedFolder)}`}
                  hint="Applied after .misty/model-guide.md and before the global guide. Also inherited by linked worktrees under this folder."
                >
                  <Textarea
                    rows={4}
                    value={folderDraft}
                    placeholder="Example: Use Codex at high effort for Rust backend crates and Claude Sonnet for UI updates."
                    onChange={(event) => handleFolderDraftChange(event.target.value)}
                    onBlur={() => commitFolder(selectedFolder, folderDraft)}
                  />
                </Field>
              </div>
            ) : (
              <EmptyState inline title="Choose a folder to add workspace rules" />
            )}
          </div>
        </Row>
      </Section>
      {savedWorkspaceEntries.length > 0 ? (
        <Section title="Saved folder guides">
          {savedWorkspaceEntries.map(([folder, text]) => (
            <ListRow
              key={folder}
              label={folderLabel(folder)}
              description={previewSnippet(text)}
              selected={folder === selectedFolder}
              onOpen={() => setSelectedFolder(folder)}
              trailing={
                <RowTools reveal="hover">
                  <IconButton
                    label={`Remove guide for ${folderLabel(folder)}`}
                    variant="quiet"
                    onClick={(event) => {
                      event.stopPropagation();
                      void handleRemoveFolderOverride(folder);
                    }}
                  >
                    <Trash2 />
                  </IconButton>
                </RowTools>
              }
              menu={
                <>
                  <MenuItem label="Edit" onSelect={() => setSelectedFolder(folder)} />
                  <MenuItem
                    label="Remove"
                    danger
                    onSelect={() => void handleRemoveFolderOverride(folder)}
                  />
                </>
              }
            />
          ))}
        </Section>
      ) : null}
      {confirmDialog}
    </>
  );
}

export default ModelSelectionGuideSection;
