import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { Globe, Upload } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  FieldError,
  FileInput,
  MigrationDialog,
  OptionSelect,
  PaneLoading,
  RowGroup,
  RowItem,
  Surface,
  Switch,
  Text,
  notify,
  type MigrationSourceItem,
} from "@misty-ui/desktop";
import {
  closeMigrationModal,
  markMigrationBatchUndone,
  recordMigrationBatch,
  registerMigrationUndoHandler,
  useMigrationModalStore,
} from "@features/account/migrations";
import { changeLibrary } from "@features/browser/place/browserTabs";
import { invoke } from "@api/native/invoke";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";
import {
  discoverBrowserProfiles,
  parseNetscapeBookmarksHtml,
  readBrowserProfileData,
  type BrowserProfileDataResponse,
  type DiscoveredBrowserProfile,
  type ImportedBrowserBookmark,
} from "./browserMigration";
import {
  importBrowserCookies,
  listCookieBrowserSources,
  type CookieBrowserSource,
} from "./browserProfiles";

const HTML_FALLBACK_ID = "__netscape_html__";

export function BrowserMigrationDialog() {
  const openSurface = useMigrationModalStore((state) => state.openSurface);
  const open = openSurface === "browser";
  const fileRef = useRef<HTMLInputElement | null>(null);

  const [profiles, setProfiles] = useState<DiscoveredBrowserProfile[]>([]);
  const [cookieSources, setCookieSources] = useState<CookieBrowserSource[]>([]);
  const [selectedSourceId, setSelectedSourceId] = useState<string | null>(null);
  const [profileData, setProfileData] = useState<BrowserProfileDataResponse | null>(null);
  const [htmlBookmarks, setHtmlBookmarks] = useState<ImportedBrowserBookmark[]>([]);
  const [includeBookmarks, setIncludeBookmarks] = useState(true);
  const [includeHistory, setIncludeHistory] = useState(false);
  const [includeCookies, setIncludeCookies] = useState(false);
  const [targetProfileId, setTargetProfileId] = useState("default");
  const [loading, setLoading] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [addedFavoriteIds, setAddedFavoriteIds] = useState<string[]>([]);
  const [lastBatchId, setLastBatchId] = useState<string | null>(null);

  useEffect(() => {
    return registerMigrationUndoHandler("browser", async (batch) => {
      const favIds = new Set(
        Array.isArray(batch.meta?.favoriteIds) ? (batch.meta.favoriteIds as string[]) : [],
      );
      if (favIds.size > 0) {
        changeLibrary((library) => ({
          ...library,
          favorites: library.favorites.filter((site) => !favIds.has(site.id)),
        }));
      }
    });
  }, []);

  const loadProfiles = useCallback(async () => {
    setLoading(true);
    setError(null);
    try {
      const [found, cookies] = await Promise.all([
        discoverBrowserProfiles().catch(() => []),
        hasTauriInternals() ? listCookieBrowserSources().catch(() => []) : Promise.resolve([]),
      ]);
      setProfiles(found);
      setCookieSources(cookies);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  }, []);

  useEffect(() => {
    if (!open) {
      setSelectedSourceId(null);
      setProfileData(null);
      setHtmlBookmarks([]);
      setIncludeBookmarks(true);
      setIncludeHistory(false);
      setIncludeCookies(false);
      setError(null);
      setAddedFavoriteIds([]);
      setLastBatchId(null);
      return;
    }
    void loadProfiles();
  }, [loadProfiles, open]);

  const handleSelectSource = async (next: string | null) => {
    setSelectedSourceId(next);
    setProfileData(null);
    setHtmlBookmarks([]);
    setError(null);
    setLastBatchId(null);
    if (!next || next === HTML_FALLBACK_ID) return;
    setLoading(true);
    try {
      const data = await readBrowserProfileData(next);
      setProfileData(data);
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setLoading(false);
    }
  };

  const sources: MigrationSourceItem[] = useMemo(() => {
    const items: MigrationSourceItem[] = profiles.map((p) => ({
      id: p.id,
      title: `${p.browserLabel} (${p.profileName})`,
      subtitle:
        [
          p.hasBookmarks ? "Bookmarks" : null,
          p.hasExtensions ? "Extensions" : null,
          p.hasHistory ? "Recent history" : null,
        ]
          .filter(Boolean)
          .join(", ") || "Local profile",
      mark: p.browser,
    }));
    items.push({
      id: HTML_FALLBACK_ID,
      title: "Bookmarks HTML file",
      subtitle: "Import Netscape bookmarks.html exported from Chrome, Safari, Firefox, or Edge",
      icon: <Globe aria-hidden="true" />,
    });
    return items;
  }, [profiles]);

  const activeBookmarks =
    selectedSourceId === HTML_FALLBACK_ID ? htmlBookmarks : (profileData?.bookmarks ?? []);

  const matchingCookieSource = useMemo(() => {
    if (!profileData) return undefined;
    return cookieSources.find(
      (c) =>
        c.available &&
        c.browser
          .toLowerCase()
          .includes(profileData.browser.replace("microsoft-", "").toLowerCase()),
    );
  }, [cookieSources, profileData]);

  const handleHtmlPicked = async (file: File | undefined) => {
    if (!file) return;
    setError(null);
    try {
      const parsed = parseNetscapeBookmarksHtml(await file.text());
      setHtmlBookmarks(parsed);
    } catch (reason) {
      setError(errorText(reason));
    }
  };

  const handleImport = async () => {
    if (!selectedSourceId) return;
    setImporting(true);
    setError(null);
    const batchId = `brw_${crypto.randomUUID()}`;
    const newFavIds: string[] = [];
    let cookieCount = 0;

    try {
      const sitesToAdd: { title: string; url: string }[] = [];
      if (includeBookmarks) {
        for (const bm of activeBookmarks.slice(0, 100)) {
          sitesToAdd.push({ title: bm.title, url: bm.url });
        }
      }
      if (includeHistory && profileData) {
        for (const h of profileData.history.slice(0, 20)) {
          sitesToAdd.push({ title: h.title, url: h.url });
        }
      }

      if (sitesToAdd.length > 0) {
        changeLibrary((library) => {
          const existingUrls = new Set(library.favorites.map((f) => f.url));
          const additions = sitesToAdd
            .filter((s) => !existingUrls.has(s.url))
            .map((s) => {
              const id = `fav_${crypto.randomUUID()}`;
              newFavIds.push(id);
              existingUrls.add(s.url);
              return { id, url: s.url, title: s.title };
            });
          return { ...library, favorites: [...library.favorites, ...additions] };
        });
      }

      if (includeCookies && matchingCookieSource && hasTauriInternals()) {
        const res = await importBrowserCookies({
          sourceId: matchingCookieSource.id,
          profileId: targetProfileId,
        });
        cookieCount = res.imported;
      }

      const totalCount = newFavIds.length + cookieCount;
      setAddedFavoriteIds(newFavIds);
      setLastBatchId(batchId);
      recordMigrationBatch({
        id: batchId,
        surface: "browser",
        source: profileData?.browser || "html",
        label: `${newFavIds.length} bookmark${newFavIds.length === 1 ? "" : "s"}${cookieCount ? `, ${cookieCount} cookies` : ""}`,
        itemCount: totalCount,
        meta: { favoriteIds: newFavIds },
      });
      notify({
        message: `Imported ${newFavIds.length} bookmark${newFavIds.length === 1 ? "" : "s"}${cookieCount ? ` and ${cookieCount} local cookies` : ""}.`,
      });
    } catch (reason) {
      const msg = errorText(reason);
      setError(msg);
      notify({ tone: "error", message: msg });
    } finally {
      setImporting(false);
    }
  };

  const handleUndo = async () => {
    if (!lastBatchId || addedFavoriteIds.length === 0) return;
    const drop = new Set(addedFavoriteIds);
    changeLibrary((library) => ({
      ...library,
      favorites: library.favorites.filter((site) => !drop.has(site.id)),
    }));
    markMigrationBatchUndone(lastBatchId);
    setAddedFavoriteIds([]);
    setLastBatchId(null);
    notify({ message: "Imported bookmarks removed." });
  };

  const installExtension = async (extId: string, name: string) => {
    if (!hasTauriInternals()) return;
    try {
      await invoke("browser_extension_install_web_store", { extensionId: extId });
      notify({ message: `Installing ${name} in Misty Browser.` });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    }
  };

  const canImport =
    !lastBatchId &&
    ((includeBookmarks && activeBookmarks.length > 0) ||
      (includeHistory && (profileData?.history.length ?? 0) > 0) ||
      (includeCookies && Boolean(matchingCookieSource)));

  return (
    <MigrationDialog
      open={open}
      onOpenChange={(next) => {
        if (!next) closeMigrationModal();
      }}
      size="lg"
      title="Import browser profile"
      description="Copy bookmarks, extension lists, recent history, or opt-in local cookies into Misty Browser. Saved passwords are never copied or synced."
      sources={sources}
      selectedSourceId={selectedSourceId}
      onSelectSource={(next) => void handleSelectSource(next)}
      busy={loading || importing}
      confirmLabel="Import"
      confirmDisabled={!canImport}
      hideConfirm={Boolean(lastBatchId)}
      onConfirm={() => void handleImport()}
      onUndo={lastBatchId && addedFavoriteIds.length > 0 ? () => void handleUndo() : undefined}
    >
      <div className="grid gap-3">
        <FileInput
          ref={fileRef}
          accept=".html,.htm,text/html"
          onChange={(e) => {
            void handleHtmlPicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />

        {selectedSourceId === HTML_FALLBACK_ID ? (
          <div className="flex items-center gap-2">
            <Button variant="secondary" icon={Upload} onClick={() => fileRef.current?.click()}>
              Choose bookmarks.html
            </Button>
            {htmlBookmarks.length > 0 ? <Badge>{htmlBookmarks.length} bookmarks</Badge> : null}
          </div>
        ) : loading ? (
          <PaneLoading label="Reading browser profile" inline />
        ) : profileData ? (
          <>
            <Field label="Target Misty browser profile">
              <OptionSelect
                aria-label="Target Misty browser profile"
                value={targetProfileId}
                options={[{ value: "default", label: "Default personal profile" }]}
                onValueChange={setTargetProfileId}
              />
            </Field>

            <RowGroup>
              <RowItem multiline>
                <Checkbox
                  checked={includeBookmarks}
                  onCheckedChange={(v) => setIncludeBookmarks(Boolean(v))}
                />
                <div className="grid min-w-0 flex-1 gap-0.5">
                  <Text size="control" weight="medium">
                    Bookmarks &amp; folders ({profileData.bookmarks.length})
                  </Text>
                  <Text size="meta" tone="muted">
                    Add bookmarks to Misty Browser favorites.
                  </Text>
                </div>
              </RowItem>
              <RowItem multiline>
                <Checkbox
                  checked={includeHistory}
                  onCheckedChange={(v) => setIncludeHistory(Boolean(v))}
                />
                <div className="grid min-w-0 flex-1 gap-0.5">
                  <Text size="control" weight="medium">
                    Top recent history suggestions ({profileData.history.length})
                  </Text>
                  <Text size="meta" tone="muted">
                    Save frequently visited sites for quick access.
                  </Text>
                </div>
              </RowItem>
              {matchingCookieSource ? (
                <RowItem multiline>
                  <div className="grid min-w-0 flex-1 gap-0.5">
                    <Text size="control" weight="medium">
                      Opt-in local cookies (never synced)
                    </Text>
                    <Text size="meta" tone="muted" wrap>
                      Copy session cookies locally into this Misty CEF profile. Passwords are never
                      read.
                    </Text>
                  </div>
                  <Switch
                    aria-label="Opt-in local cookies"
                    checked={includeCookies}
                    onCheckedChange={setIncludeCookies}
                  />
                </RowItem>
              ) : null}
            </RowGroup>

            {profileData.extensions.length > 0 ? (
              <div className="grid gap-1.5">
                <Text size="caption" weight="medium" tone="muted">
                  Installed MV3 extensions ({profileData.extensions.length})
                </Text>
                <RowGroup>
                  {profileData.extensions.slice(0, 12).map((ext) => (
                    <RowItem key={ext.id}>
                      <Text size="control" className="min-w-0 flex-1">
                        {ext.name}
                      </Text>
                      <Button
                        size="sm"
                        variant="quiet"
                        onClick={() => void installExtension(ext.id, ext.name)}
                      >
                        Install
                      </Button>
                    </RowItem>
                  ))}
                </RowGroup>
              </div>
            ) : null}
          </>
        ) : null}

        {error ? <FieldError message={error} /> : null}
        {lastBatchId ? (
          <Surface tone="faint" radius="md" className="p-3">
            <Text size="meta" tone="bright">
              Browser data imported into Misty Browser on this computer.
            </Text>
          </Surface>
        ) : null}
      </div>
    </MigrationDialog>
  );
}
