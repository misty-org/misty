import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  OptionSelect,
  PaneLoading,
  Text,
  notify,
} from "@misty/ui";
import {
  importBrowserCookies,
  listCookieBrowserSources,
  type CookieBrowserSource,
  type CookieImportResult,
  type ProfileCookieImportMeta,
} from "./browser_profiles";

const messageOf = (error: unknown, fallback: string) =>
  error instanceof Error ? error.message : typeof error === "string" && error ? error : fallback;

export function CookieImportDialog({
  name,
  store,
  last,
  onClose,
  onImported,
}: {
  name: string;
  store: string;
  last?: ProfileCookieImportMeta;
  onClose: () => void;
  onImported?: (result: CookieImportResult) => void;
}) {
  const [sources, setSources] = useState<CookieBrowserSource[]>([]);
  const [sourceId, setSourceId] = useState("");
  const [domainsText, setDomainsText] = useState(last?.domains?.join(", ") ?? "");
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState("");
  const lastSource = last?.sourceId;

  useEffect(() => {
    let open = true;
    listCookieBrowserSources()
      .then((found) => {
        if (!open) return;
        const available = found.filter((source) => source.available);
        setSources(available);
        setSourceId(
          available.find((source) => source.id === lastSource)?.id ?? available[0]?.id ?? "",
        );
      })
      .catch((reason) => {
        if (open) setError(messageOf(reason, "Could not inspect local browsers."));
      })
      .finally(() => {
        if (open) setLoading(false);
      });
    return () => {
      open = false;
    };
  }, [lastSource]);

  const confirm = async () => {
    if (!sourceId || importing) return;
    setImporting(true);
    setError("");
    try {
      const domains = domainsText
        .split(",")
        .map((domain) => domain.trim())
        .filter(Boolean);
      const result = await importBrowserCookies({
        sourceId,
        profileId: store,
        ...(domains.length ? { domains } : {}),
      });
      onImported?.(result);
      notify({
        message: `Imported ${result.imported} cookies from ${result.browser} into ${name}.`,
      });
      onClose();
    } catch (reason) {
      setError(messageOf(reason, "Cookie import failed."));
    } finally {
      setImporting(false);
    }
  };

  return (
    <Dialog open onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{`Import cookies into ${name}`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            {loading ? (
              <PaneLoading inline label="Scanning installed browsers" />
            ) : sources.length > 0 ? (
              <Field label="Source browser">
                <OptionSelect
                  aria-label="Source browser"
                  value={sourceId}
                  options={sources.map((source) => ({
                    value: source.id,
                    label: `${source.browser} (${source.profileName})`,
                  }))}
                  onValueChange={setSourceId}
                />
              </Field>
            ) : (
              <Text size="meta" tone="muted" wrap>
                No readable local browser cookie stores found.
              </Text>
            )}
            <Field label="Domain filter (optional, comma-separated)">
              <Input
                aria-label="Domain filter"
                value={domainsText}
                onChange={(event) => setDomainsText(event.target.value)}
                placeholder="github.com, linear.app"
              />
            </Field>
            {error && (
              <Text role="alert" size="meta" tone="danger" wrap>
                {error}
              </Text>
            )}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="secondary" disabled={importing} onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="primary"
            disabled={importing || !sourceId}
            onClick={() => void confirm()}
          >
            Import
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
