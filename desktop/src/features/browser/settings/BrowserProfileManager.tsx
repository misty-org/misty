import { useState } from "react";
import { Cookie, Copy, Plus, RefreshCw, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  EmptyState,
  IconButton,
  Input,
  OverflowFadeText,
  SectionHeading,
  Text,
  notify,
} from "@misty-ui/desktop";
import { readAPIAccountId } from "@/api/client/session";
import { accountScopeFor, currentProfile } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  browserProfileScope,
  cloneBrowserProfile,
  createBrowserProfile,
  recordProfileCookieImport,
  removeBrowserProfile,
  useBrowserProfiles,
  type NamedBrowserProfile,
} from "./browserProfiles";
import { CookieImportDialog } from "./CookieImportDialog";

export function BrowserProfileManager({
  account,
  profileId,
}: {
  account?: string;
  profileId?: string;
}) {
  const resolvedAccount = accountScopeFor(account ?? readAPIAccountId());
  const resolvedProfile = profileId ?? currentProfile().id ?? "default";
  const scope = browserProfileScope(resolvedAccount, resolvedProfile);
  const profiles = useBrowserProfiles(scope);

  const [newName, setNewName] = useState("");
  const [formError, setFormError] = useState("");
  const [importTarget, setImportTarget] = useState<NamedBrowserProfile | null>(null);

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

  return (
    <div className="flex flex-col gap-3 border-t border-edge pt-4">
      <SectionHeading title="Named profiles" />
      <Text size="meta" tone="muted" wrap>
        Each profile keeps its own sign-ins, apart from your Browser.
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
          inline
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
                    : "No imported cookies"}
                </Text>
              </div>
              <div className="flex items-center gap-1.5">
                <Button
                  size="sm"
                  variant="quiet"
                  disabled={!desktop}
                  onClick={() => setImportTarget(profile)}
                >
                  {profile.lastCookieImport?.imported ? <RefreshCw /> : <Cookie />}
                  {profile.lastCookieImport?.imported ? "Refresh cookies" : "Import cookies"}
                </Button>
                <IconButton label={`Clone ${profile.name}`} onClick={() => handleClone(profile)}>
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

      {importTarget && (
        <CookieImportDialog
          key={importTarget.id}
          name={importTarget.name}
          store={importTarget.dataStoreIdentifier}
          last={importTarget.lastCookieImport}
          onClose={() => setImportTarget(null)}
          onImported={(result) =>
            recordProfileCookieImport(scope, importTarget.id, {
              sourceId: result.sourceId,
              browser: result.browser,
              imported: result.imported,
              importedAt: Date.now(),
              domains: result.domains,
            })
          }
        />
      )}
    </div>
  );
}
