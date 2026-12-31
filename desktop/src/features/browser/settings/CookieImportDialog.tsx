import { useEffect, useRef, useState } from "react";
import { Upload } from "lucide-react";
import {
  Button,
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
  PaneLoading,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import {
  importBrowserCookies,
  listCookieBrowserSources,
  type CookieBrowserSource,
  type CookieImportResult,
  type ProfileCookieImportMeta,
} from "./browserProfiles";

const FILE_SOURCE_ID = "file:cookies";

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
  const [cookieFileText, setCookieFileText] = useState("");
  const [cookieFileName, setCookieFileName] = useState("");
  const [loading, setLoading] = useState(true);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState("");
  const fileInputRef = useRef<HTMLInputElement>(null);
  const lastSource = last?.sourceId;

  useEffect(() => {
    let open = true;
    listCookieBrowserSources()
      .then((found) => {
        if (!open) return;
        const available = found.filter((source) => source.available);
        setSources(available);
        setSourceId(
          lastSource === FILE_SOURCE_ID
            ? FILE_SOURCE_ID
            : (available.find((source) => source.id === lastSource)?.id ??
                available[0]?.id ??
                FILE_SOURCE_ID),
        );
      })
      .catch((reason) => {
        if (open) {
          setError(messageOf(reason, "Could not inspect local browsers."));
          setSourceId(FILE_SOURCE_ID);
        }
      })
      .finally(() => {
        if (open) setLoading(false);
      });
    return () => {
      open = false;
    };
  }, [lastSource]);

  const isFileMode = sourceId === FILE_SOURCE_ID;

  const handlePickFile = (file: File | undefined) => {
    if (!file) return;
    setCookieFileName(file.name);
    void file.text().then(
      (text) => setCookieFileText(text),
      () => setError("Couldn't read that cookie file."),
    );
  };

  const confirm = async () => {
    if (!sourceId || importing) return;
    if (isFileMode && !cookieFileText.trim()) {
      setError("Choose or paste a Netscape (.txt) or JSON cookie file first.");
      return;
    }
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
        ...(isFileMode ? { cookieFileText, cookieFileName: cookieFileName || "Cookie file" } : {}),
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

  const options = [
    ...sources.map((source) => ({
      value: source.id,
      label: `${source.browser} (${source.profileName})`,
    })),
    { value: FILE_SOURCE_ID, label: "Cookie file (Netscape .txt or JSON)" },
  ];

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
            ) : (
              <Field label="Source">
                <OptionSelect
                  aria-label="Cookie source"
                  value={sourceId}
                  options={options}
                  onValueChange={setSourceId}
                />
              </Field>
            )}
            {isFileMode ? (
              <div className="flex flex-col gap-2">
                <FileInput
                  ref={fileInputRef}
                  accept=".txt,.json,text/plain,application/json"
                  onChange={(event) => handlePickFile(event.target.files?.[0])}
                />
                <div className="flex items-center justify-between gap-2">
                  <Button
                    variant="secondary"
                    size="sm"
                    icon={Upload}
                    disabled={importing}
                    onClick={() => fileInputRef.current?.click()}
                  >
                    Choose cookie file…
                  </Button>
                  {cookieFileName ? (
                    <Text size="caption" tone="muted">
                      {cookieFileName}
                    </Text>
                  ) : null}
                </div>
                <Textarea
                  variant="code"
                  aria-label="Cookie file contents"
                  rows={4}
                  placeholder="Or paste Netscape cookies.txt or JSON cookie array…"
                  value={cookieFileText}
                  disabled={importing}
                  onChange={(event) => setCookieFileText(event.target.value)}
                />
              </div>
            ) : null}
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
            disabled={importing || !sourceId || (isFileMode && !cookieFileText.trim())}
            onClick={() => void confirm()}
          >
            Import
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
