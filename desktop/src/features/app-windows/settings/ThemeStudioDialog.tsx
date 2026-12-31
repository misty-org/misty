import { useEffect, useMemo, useRef, useState } from "react";
import { Copy, Download, Palette, Pipette, Plus, Trash2, Upload } from "lucide-react";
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
  FileInput,
  Input,
  OptionSelect,
  Spinner,
  Surface,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { appThemeSnapshot } from "@/features/settings/appTheme";
import {
  allThemes,
  applyNamedThemeForMode,
  deleteCustomTheme,
  importFromOpenVsx,
  importVsixFile,
  parseVsCodeThemeJson,
  readThemePicks,
  saveCustomTheme,
  writeThemePicks,
  type NamedThemeDefinition,
} from "@/features/settings/appTheme";
import { errorText } from "@/shared/lib/format";
import { ThemeTile } from "./ThemeTile";

type StudioTab = "pick" | "edit" | "import";

export function ThemeStudioDialog({ open, onClose }: { open: boolean; onClose(): void }) {
  const [tab, setTab] = useState<StudioTab>("pick");
  const [themes, setThemes] = useState<NamedThemeDefinition[]>(() => allThemes());
  const [picks, setPicks] = useState(() => readThemePicks());

  // Editor state
  const [editingId, setEditingId] = useState<string>(() => picks.dark || "misty-dark");
  const [draft, setDraft] = useState<NamedThemeDefinition>(() => {
    const found = allThemes().find((t) => t.id === (picks.dark || "misty-dark")) ?? allThemes()[0]!;
    return { ...found, colors: { ...found.colors } };
  });

  // Import state
  const [openVsxQuery, setOpenVsxQuery] = useState("");
  const [jsonInput, setJsonInput] = useState("");
  const [importing, setImporting] = useState<"openvsx" | "file" | null>(null);
  const vsixRef = useRef<HTMLInputElement | null>(null);

  const darkThemes = useMemo(() => themes.filter((t) => t.mode === "dark"), [themes]);
  const lightThemes = useMemo(() => themes.filter((t) => t.mode === "light"), [themes]);

  useEffect(() => {
    if (!open) return;
    const latestThemes = allThemes();
    const latestPicks = readThemePicks();
    const activeMode = appThemeSnapshot().mode;
    const activeId = activeMode === "light" ? latestPicks.light : latestPicks.dark;
    const activeTheme = latestThemes.find((t) => t.id === activeId) ?? latestThemes[0]!;
    setThemes(latestThemes);
    setPicks(latestPicks);
    setEditingId(activeTheme.id);
    setDraft({ ...activeTheme, colors: { ...activeTheme.colors } });
  }, [open]);

  const applyPicks = (next: { dark: string; light: string }) => {
    setPicks(next);
    writeThemePicks(next);
    applyNamedThemeForMode(appThemeSnapshot().mode);
  };

  const selectForEdit = (id: string) => {
    const found = themes.find((t) => t.id === id);
    if (!found) return;
    setEditingId(id);
    setDraft({ ...found, colors: { ...found.colors } });
  };

  const pickColorFromInterface = async (field: keyof NamedThemeDefinition["colors"]) => {
    const EyeDropperCtor = (
      window as unknown as { EyeDropper?: new () => { open(): Promise<{ sRGBHex: string }> } }
    ).EyeDropper;
    if (typeof EyeDropperCtor === "function") {
      try {
        const res = await new EyeDropperCtor().open();
        if (res?.sRGBHex) {
          setDraft((prev) => ({
            ...prev,
            colors: { ...prev.colors, [field]: res.sRGBHex },
          }));
          notify({ message: `Sampled ${res.sRGBHex} into ${field}.` });
        }
        return;
      } catch {
        return;
      }
    }
    // Fallback: inspect computed theme CSS variables directly from the live DOM
    const style = getComputedStyle(document.documentElement);
    const readVar = (...names: string[]) => {
      for (const name of names) {
        const value = style.getPropertyValue(name).trim();
        if (value) return value;
      }
      return "";
    };
    const sampled =
      field === "canvas"
        ? readVar("--misty-theme-bg", "--misty-theme-workspace") || "#0f0f11"
        : field === "surface"
          ? readVar("--misty-theme-sidebar", "--misty-theme-card") || "#151518"
          : field === "foreground"
            ? readVar("--misty-theme-text", "--misty-theme-text-bright") || "#e6e6e9"
            : field === "muted"
              ? readVar("--misty-theme-text-muted", "--workspace-tab-muted") || "#8a8a93"
              : field === "border"
                ? readVar("--misty-theme-border", "--misty-theme-border-strong") || "#242429"
                : readVar("--misty-accent", "--misty-theme-active") || "#5186e8";
    setDraft((prev) => ({ ...prev, colors: { ...prev.colors, [field]: sampled } }));
    notify({ message: `Inspected ${sampled} from the active interface.` });
  };

  const saveDraft = () => {
    const name = draft.name.trim() || "Custom Theme";
    const id = draft.builtIn
      ? `custom-${name.toLowerCase().replace(/[^a-z0-9]+/g, "-")}-${Date.now().toString(36).slice(-4)}`
      : draft.id;
    const saved: NamedThemeDefinition = { ...draft, id, name, builtIn: false };
    saveCustomTheme(saved);
    const updated = allThemes();
    setThemes(updated);
    setEditingId(saved.id);
    setDraft(saved);
    const nextPicks =
      saved.mode === "light" ? { ...picks, light: saved.id } : { ...picks, dark: saved.id };
    applyPicks(nextPicks);
    notify({ message: `Saved and applied theme "${saved.name}".` });
  };

  const removeCustom = (id: string) => {
    deleteCustomTheme(id);
    const updated = allThemes();
    setThemes(updated);
    const nextPicks = {
      dark: picks.dark === id ? "misty-dark" : picks.dark,
      light: picks.light === id ? "misty-light" : picks.light,
    };
    applyPicks(nextPicks);
    selectForEdit("misty-dark");
    notify({ message: "Removed custom theme." });
  };

  const finishImported = (imported: NamedThemeDefinition[]) => {
    for (const t of imported) saveCustomTheme(t);
    setThemes(allThemes());
    const first = imported[0]!;
    const nextPicks =
      first.mode === "light" ? { ...picks, light: first.id } : { ...picks, dark: first.id };
    applyPicks(nextPicks);
    selectForEdit(first.id);
    setTab("pick");
    notify({
      message: `Imported ${imported.length} theme${imported.length === 1 ? "" : "s"} (${first.name}).`,
    });
  };

  const handleOpenVsx = async () => {
    if (!openVsxQuery.trim()) return;
    setImporting("openvsx");
    try {
      finishImported(await importFromOpenVsx(openVsxQuery));
      setOpenVsxQuery("");
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setImporting(null);
    }
  };

  const handleJsonImport = () => {
    if (!jsonInput.trim()) return;
    try {
      const parsed = parseVsCodeThemeJson(jsonInput);
      finishImported([parsed]);
      setJsonInput("");
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    }
  };

  const handleVsixFile = async (file: File) => {
    setImporting("file");
    try {
      finishImported(await importVsixFile(file));
    } catch (cause) {
      notify({ tone: "error", message: errorText(cause) });
    } finally {
      setImporting(null);
    }
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <Palette className="text-tone-blue" aria-hidden="true" />
            <DialogTitle>Themes &amp; Theme Editor</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <ChoiceGroup<StudioTab>
            label="Theme studio tab"
            value={tab}
            onChange={setTab}
            options={[
              { value: "pick", label: `Library (${themes.length})` },
              { value: "edit", label: "Theme editor" },
              { value: "import", label: "Import VS Code" },
            ]}
          />

          {tab === "pick" ? (
            <div className="flex flex-col gap-4">
              <div className="grid grid-cols-1 gap-3 sm:grid-cols-2">
                <Field label="Dark mode theme">
                  <OptionSelect
                    aria-label="Dark mode theme"
                    value={picks.dark}
                    options={darkThemes.map((t) => ({ value: t.id, label: t.name }))}
                    onValueChange={(dark) => applyPicks({ ...picks, dark })}
                  />
                </Field>
                <Field label="Light mode theme">
                  <OptionSelect
                    aria-label="Light mode theme"
                    value={picks.light}
                    options={lightThemes.map((t) => ({ value: t.id, label: t.name }))}
                    onValueChange={(light) => applyPicks({ ...picks, light })}
                  />
                </Field>
              </div>
              <div className="grid grid-cols-2 gap-2 sm:grid-cols-3">
                {themes.map((theme) => {
                  const selected =
                    (theme.mode === "dark" && picks.dark === theme.id) ||
                    (theme.mode === "light" && picks.light === theme.id);
                  return (
                    <ThemeTile
                      key={theme.id}
                      theme={theme}
                      selected={selected}
                      onPick={() =>
                        applyPicks(
                          theme.mode === "light"
                            ? { ...picks, light: theme.id }
                            : { ...picks, dark: theme.id },
                        )
                      }
                    />
                  );
                })}
              </div>
            </div>
          ) : null}

          {tab === "edit" ? (
            <div className="flex flex-col gap-3">
              <div className="flex flex-wrap items-end gap-2">
                <Field label="Base theme" className="flex-1">
                  <OptionSelect
                    aria-label="Theme to edit"
                    value={editingId}
                    options={themes.map((t) => ({ value: t.id, label: t.name }))}
                    onValueChange={selectForEdit}
                  />
                </Field>
                <Field label="Theme name" className="flex-1">
                  <Input
                    value={draft.name}
                    onChange={(e) => setDraft((prev) => ({ ...prev, name: e.target.value }))}
                  />
                </Field>
                <ChoiceGroup<"dark" | "light">
                  label="Base mode"
                  size="sm"
                  value={draft.mode}
                  onChange={(mode) => setDraft((prev) => ({ ...prev, mode }))}
                  options={[
                    { value: "dark", label: "Dark" },
                    { value: "light", label: "Light" },
                  ]}
                />
              </div>

              <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
                {(
                  [
                    ["canvas", "Canvas background"],
                    ["surface", "Sidebar / surface"],
                    ["foreground", "Primary text"],
                    ["muted", "Muted text"],
                    ["accent", "Accent color"],
                    ["border", "Borders & dividers"],
                  ] as const
                ).map(([key, label]) => (
                  <div
                    key={key}
                    className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border border-[var(--workbench-divider)] px-2.5 py-1.5"
                  >
                    <Text size="caption">{label}</Text>
                    <div className="flex items-center gap-1.5">
                      <Input
                        type="color"
                        variant="compact"
                        aria-label={label}
                        value={draft.colors[key] || "#3b82f6"}
                        onChange={(e) =>
                          setDraft((prev) => ({
                            ...prev,
                            colors: { ...prev.colors, [key]: e.target.value },
                          }))
                        }
                        className="w-10 cursor-pointer"
                      />
                      <Input
                        className="w-24"
                        value={draft.colors[key]}
                        onChange={(e) =>
                          setDraft((prev) => ({
                            ...prev,
                            colors: { ...prev.colors, [key]: e.target.value },
                          }))
                        }
                      />
                      <Button
                        size="sm"
                        variant="quiet"
                        icon={Pipette}
                        aria-label={`Pick ${label} from interface`}
                        onClick={() => void pickColorFromInterface(key)}
                      />
                    </div>
                  </div>
                ))}
              </div>

              <Surface
                tone="faint"
                radius="md"
                className="flex items-center justify-between gap-2 p-2.5"
              >
                <div className="flex items-center gap-1.5">
                  <Button
                    size="sm"
                    variant="secondary"
                    icon={Copy}
                    onClick={() => {
                      void navigator.clipboard?.writeText(JSON.stringify(draft, null, 2));
                      notify({ message: "Copied theme JSON to share." });
                    }}
                  >
                    Copy share JSON
                  </Button>
                  {!draft.builtIn ? (
                    <Button
                      size="sm"
                      variant="danger"
                      icon={Trash2}
                      onClick={() => removeCustom(draft.id)}
                    >
                      Delete
                    </Button>
                  ) : null}
                </div>
                <Button size="sm" variant="primary" icon={Plus} onClick={saveDraft}>
                  {draft.builtIn ? "Save as custom theme" : "Save theme"}
                </Button>
              </Surface>
            </div>
          ) : null}

          {tab === "import" ? (
            <div className="flex flex-col gap-4">
              <div className="flex flex-col gap-2">
                <Text size="meta" weight="medium">
                  Import from Open VSX
                </Text>
                <div className="flex items-center gap-2">
                  <Input
                    className="flex-1"
                    placeholder="dracula-theme.theme-dracula or open-vsx.org URL"
                    value={openVsxQuery}
                    onChange={(e) => setOpenVsxQuery(e.target.value)}
                  />
                  <Button
                    size="sm"
                    variant="primary"
                    icon={Download}
                    disabled={importing !== null || !openVsxQuery.trim()}
                    onClick={() => void handleOpenVsx()}
                  >
                    Import
                  </Button>
                  {importing === "openvsx" ? <Spinner label="Fetching the theme" /> : null}
                </div>
              </div>

              <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
                <Text size="meta" weight="medium">
                  Import local .vsix package
                </Text>
                <div className="flex items-center gap-2">
                  <FileInput
                    ref={vsixRef}
                    accept=".vsix,.zip"
                    onChange={(e) => {
                      const file = e.target.files?.[0];
                      if (file) void handleVsixFile(file);
                      e.target.value = "";
                    }}
                  />
                  <Button
                    size="sm"
                    variant="secondary"
                    icon={Upload}
                    disabled={importing !== null}
                    onClick={() => vsixRef.current?.click()}
                  >
                    Choose .vsix file
                  </Button>
                  {importing === "file" ? <Spinner label="Reading the package" /> : null}
                </div>
              </div>

              <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-3">
                <Text size="meta" weight="medium">
                  Paste VS Code theme JSON
                </Text>
                <Textarea
                  variant="code"
                  rows={6}
                  placeholder='{ "name": "My Theme", "type": "dark", "colors": { "editor.background": "#1a1b26", ... } }'
                  value={jsonInput}
                  onChange={(e) => setJsonInput(e.target.value)}
                />
                <div className="flex justify-end">
                  <Button
                    size="sm"
                    variant="primary"
                    disabled={!jsonInput.trim()}
                    onClick={handleJsonImport}
                  >
                    Import JSON theme
                  </Button>
                </div>
              </div>
            </div>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={onClose}>
            Done
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
