import { useCallback, useEffect, useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  IconButton,
  Input,
  Text,
  notify,
} from "@misty-ui/desktop";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";

export interface BrowserPasskeyAccount {
  credentialId: string;
  relyingPartyId: string;
  displayName?: string | null;
  name?: string | null;
  lastUsedAtMs?: number;
}

export function relyingPartyFromUrl(url: string | undefined): string {
  if (!url) return "";
  try {
    return new URL(url).hostname.toLowerCase();
  } catch {
    return "";
  }
}

export function BrowserPasskeysDialog({
  open,
  tabUrl,
  onClose,
}: {
  open: boolean;
  tabUrl?: string;
  onClose(): void;
}) {
  const rp = relyingPartyFromUrl(tabUrl);
  const [accounts, setAccounts] = useState<BrowserPasskeyAccount[]>([]);
  const [displayName, setDisplayName] = useState("");
  const [accountName, setAccountName] = useState("");
  const [busy, setBusy] = useState(false);

  const reload = useCallback(() => {
    if (!hasTauriInternals()) return;
    void invoke<BrowserPasskeyAccount[]>("browser_passkey_list", {
      relyingPartyId: rp || null,
    })
      .then(setAccounts)
      .catch(() => setAccounts([]));
  }, [rp]);

  useEffect(() => {
    if (open) reload();
  }, [open, reload]);

  const addEntry = async () => {
    if (!rp || (!displayName.trim() && !accountName.trim()) || busy) return;
    setBusy(true);
    try {
      await invoke("browser_passkey_remember", {
        account: {
          credentialId: `pk_${crypto.randomUUID().replace(/-/g, "").slice(0, 16)}`,
          relyingPartyId: rp,
          displayName: displayName.trim() || null,
          name: accountName.trim() || null,
        },
      });
      setDisplayName("");
      setAccountName("");
      reload();
      notify({ message: `Saved passkey label for ${rp}.` });
    } catch (cause) {
      notify({ tone: "error", message: cause instanceof Error ? cause.message : String(cause) });
    } finally {
      setBusy(false);
    }
  };

  const removeEntry = async (item: BrowserPasskeyAccount) => {
    await invoke("browser_passkey_forget", {
      credentialId: item.credentialId,
      relyingPartyId: item.relyingPartyId,
    }).catch(() => undefined);
    reload();
  };

  return (
    <Dialog open={open} onOpenChange={(next) => !next && onClose()}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>{rp ? `Passkeys for ${rp}` : "Passkeys"}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            <Text size="meta" tone="muted" wrap>
              Chromium handles WebAuthn authentication with your system authenticator.
            </Text>
            {accounts.length === 0 ? (
              <Text size="caption" tone="muted">
                No remembered passkey accounts{rp ? ` for ${rp}` : ""}.
              </Text>
            ) : (
              <div className="flex flex-col gap-1.5">
                {accounts.map((item) => (
                  <div
                    key={`${item.relyingPartyId}:${item.credentialId}`}
                    className="flex items-center justify-between gap-2 rounded-[var(--radius-sm)] border-[length:var(--hairline)] border-[var(--workbench-divider)] px-2.5 py-1.5"
                  >
                    <div className="min-w-0">
                      <Text size="meta">{item.displayName || item.name || "Passkey"}</Text>
                      <Text size="caption" tone="muted">
                        {item.relyingPartyId}
                        {item.name && item.displayName && item.name !== item.displayName
                          ? `, ${item.name}`
                          : ""}
                      </Text>
                    </div>
                    <IconButton label="Forget passkey" onClick={() => void removeEntry(item)}>
                      <Trash2 />
                    </IconButton>
                  </div>
                ))}
              </div>
            )}
            {rp ? (
              <div className="flex flex-col gap-2 border-t border-[var(--workbench-divider)] pt-2">
                <Field label="Display name">
                  <Input
                    value={displayName}
                    placeholder="e.g. Work account"
                    onChange={(e) => setDisplayName(e.target.value)}
                  />
                </Field>
                <Field label="Username or email">
                  <Input
                    value={accountName}
                    placeholder="you@example.com"
                    onChange={(e) => setAccountName(e.target.value)}
                  />
                </Field>
                <div className="flex justify-end">
                  <Button
                    variant="secondary"
                    size="sm"
                    icon={Plus}
                    disabled={busy || (!displayName.trim() && !accountName.trim())}
                    onClick={() => void addEntry()}
                  >
                    Remember label
                  </Button>
                </div>
              </div>
            ) : null}
          </div>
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
