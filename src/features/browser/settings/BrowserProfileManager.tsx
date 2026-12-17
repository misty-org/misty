import { useState } from "react";
import { Cookie, Copy, Plus, RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  EmptyState,
  Field,
  IconButton,
  Input,
  OptionSelect,
  OverflowFadeText,
  PaneLoading,
  SectionHeading,
  Text,
  notify,
} from "@misty/ui";
import { readAPIAccountId } from "@/api/client/session";
import { currentProfile } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  browserProfileScope,
  cloneBrowserProfile,
  createBrowserProfile,
  importBrowserCookies,
  listCookieBrowserSources,
  recordProfileCookieImport,
  removeBrowserProfile,
  useBrowserProfiles,
  type CookieBrowserSource,
  type NamedBrowserProfile,
} from "./browser_profiles";

export function BrowserProfileManager({
  account,
  profileId,
}: {
  account?: string;
  profileId?: string;
}) {
  const resolvedAccount = account ?? readAPIAccountId() ?? "local";
  const resolvedProfile = profileId ?? currentProfile().id ?? "default";
  const scope = browserProfileScope(resolvedAccount, resolvedProfile);
  const profiles = useBrowserProfiles(scope);

  const [newName, setNewName] = useState("");
  const [formError, setFormError] = useState("");
  const [importTarget, setImportTarget] = useState<NamedBrowserProfile | null>(null);
  const [sources, setSources] = useState<CookieBrowserSource[]>([]);
  const [sourceId, setSourceId] = useState("");
  const [domainsText, setDomainsText] = useState("");
  const [loadingSources, setLoadingSources] = useState(false);
  const [importing, setImporting] = useState(false);
  const [importError, setImportError] = useState("");

  const desktop = hasTauriInternals();

  const handleCreate = () => {
    setFormError("");
    try {
      createBrowserProfile(scope, newName);
      setNewName("");
      notify({ message: "Created browser profile." });
    } catch (error) {
      setFormError(error instanceof Error ? error.message : "Could not create profile.");
    }
  };

  const handleClone = (profile: NamedBrowserProfile) => {
    try {
      const cloned = cloneBrowserProfile(scope, profile.id);
      notify({ message: `Cloned profile as ${cloned.name}.` });
    } catch (error) {
      notify({
        tone: "error",
        message: error instanceof Error ? error.message : "Could not clone profile.",
      });
    }
  };

  const openCookieImport = async (profile: NamedBrowserProfile) => {
    setImportTarget(profile);
    setImportError("");
    setDomainsText(profile.lastCookieImport?.domains?.join(", ") ?? "");
    if (!desktop) {
      setSources([]);
      setSourceId("");
      return;
    }
    setLoadingSources(true);
    try {
      const found = await listCookieBrowserSources();
      const available = found.filter((s) => s.available);
      setSources(available);
      const preferred =
        profile.lastCookieImport?.sourceId &&
        available.some((s) => s.id === profile.lastCookieImport?.sourceId)
          ? profile.lastCookieImport.sourceId
          : (available[0]?.id ?? "");
      setSourceId(preferred);
    } catch (error) {
      setImportError(error instanceof Error ? error.message : "Could not inspect local browsers.");
    } finally {
      setLoadingSources(false);
    }
  };

  const confirmCookieImport = async () => {
    if (!importTarget || !sourceId || importing) return;
    setImporting(true);
    setImportError("");
    try {
      const domains = domainsText
        .split(",")
        .map((d) => d.trim())
        .filter(Boolean);
      const result = await importBrowserCookies({
        sourceId,
        profileId: importTarget.dataStoreIdentifier,
        ...(domains.length ? { domains } : {}),
      });
      recordProfileCookieImport(scope, importTarget.id, {
        sourceId: result.sourceId,
        browser: result.browser,
        imported: result.imported,
        importedAt: Date.now(),
        domains: result.domains,
      });
      notify({
        message: `Imported ${result.imported} cookies from ${result.browser} into ${importTarget.name}.`,
      });
      setImportTarget(null);
    } catch (error) {
      setImportError(error instanceof Error ? error.message : "Cookie import failed.");
    } finally {
      setImporting(false);
    }
  };

  return (
    <div className="flex flex-col gap-3 border-t border-edge pt-4">
      <SectionHeading title="Named WebKit profiles" />
      <Text size="meta" tone="muted">
        Each profile uses an isolated macOS WebKit WebsiteDataStore scoped to this account and
        desktop profile.
      </Text>

      <div className="flex items-center gap-2">
        <Input
          aria-label="New browser profile name"
          value={newName}
          onChange={(e) => setNewName(e.target.value)}
          placeholder="Work, Staging, QA..."
          className="flex-1"
        />
        <Button size="sm" variant="secondary" disabled={!newName.trim()} onClick={handleCreate}>
          <Plus />
          Add profile
        </Button>
      </div>
      {formError && (
        <Text role="alert" size="meta" tone="danger">
          {formError}
        </Text>
      )}

      {profiles.length === 0 ? (
        <EmptyState
          title="No named browser profiles"
          line="Create isolated profiles for separate logins, then optionally clone or import cookies."
        />
      ) : (
        <div className="flex flex-col gap-2">
          {profiles.map((profile) => (
            <div
              key={profile.id}
              className="flex items-center justify-between gap-2 rounded-lg border border-edge px-3 py-2"
            >
              <div className="flex min-w-0 flex-col gap-0.5">
                <div className="flex min-w-0 items-center gap-2">
                  <OverflowFadeText className="text-body font-medium">
                    {profile.name}
                  </OverflowFadeText>
                  {profile.clonedFromId && <Badge>Cloned</Badge>}
                </div>
                <Text size="meta" tone="muted">
                  {profile.lastCookieImport && profile.lastCookieImport.imported > 0
                    ? `${profile.lastCookieImport.imported} cookies from ${profile.lastCookieImport.browser}`
                    : "Isolated WebKit store"}
                </Text>
              </div>
              <div className="flex items-center gap-1.5">
                <Button
                  size="sm"
                  variant="quiet"
                  disabled={!desktop}
                  onClick={() => void openCookieImport(profile)}
                >
                  {profile.lastCookieImport?.imported ? <RefreshCw /> : <Cookie />}
                  {profile.lastCookieImport?.imported ? "Refresh cookies" : "Import cookies"}
                </Button>
                <IconButton
                  label={`Clone ${profile.name}`}
                  onClick={() => handleClone(profile)}
                >
                  <Copy />
                </IconButton>
                <IconButton
                  label={`Remove ${profile.name}`}
                  onClick={() => removeBrowserProfile(scope, profile.id)}
                >
                  <Trash2 />
                </IconButton>
              </div>
            </div>
          ))}
        </div>
      )}

      <Dialog open={Boolean(importTarget)} onOpenChange={(next) => !next && setImportTarget(null)}>
        <DialogContent>
          <DialogHeader>
            <DialogTitle>
              {importTarget ? `Import cookies into ${importTarget.name}` : "Import cookies"}
            </DialogTitle>
          </DialogHeader>
          <DialogBody>
            <div className="flex flex-col gap-3">
              <Text size="meta" tone="muted">
                Confirm to copy matching cookies from a local browser profile into this isolated
                WebKit store. Cookies never leave this computer.
              </Text>
              {loadingSources ? (
                <PaneLoading inline label="Scanning installed browsers" />
              ) : sources.length > 0 ? (
                <Field label="Source browser">
                  <OptionSelect
                    aria-label="Source browser"
                    value={sourceId}
                    options={sources.map((s) => ({
                      value: s.id,
                      label: `${s.browser} (${s.profileName})`,
                    }))}
                    onValueChange={setSourceId}
                  />
                </Field>
              ) : (
                <Text size="meta" tone="muted">
                  No readable local browser cookie stores found.
                </Text>
              )}
              <Field label="Domain filter (optional, comma-separated)">
                <Input
                  aria-label="Domain filter"
                  value={domainsText}
                  onChange={(e) => setDomainsText(e.target.value)}
                  placeholder="github.com, linear.app"
                />
              </Field>
              {importError && (
                <Text role="alert" size="meta" tone="danger">
                  {importError}
                </Text>
              )}
            </div>
          </DialogBody>
          <DialogFooter>
            <Button
              variant="secondary"
              disabled={importing}
              onClick={() => setImportTarget(null)}
            >
              Cancel
            </Button>
            <Button
              variant="primary"
              disabled={importing || !sourceId}
              onClick={() => void confirmCookieImport()}
            >
              Confirm import
            </Button>
          </DialogFooter>
        </DialogContent>
      </Dialog>
    </div>
  );
}
