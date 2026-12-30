import { useEffect, useState, type FormEvent } from "react";
import { Smartphone, Trash2 } from "lucide-react";
import { Button, Field, Input, PaneLoading, RowGroupStack, Surface, Text, notify } from "@misty/ui";
import {
  deviceCodePlaceholder,
  formatDeviceCode,
  isDeviceCode,
  openDeviceApproval,
  useSessionsStore,
  useUserStore,
} from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { platformLabel } from "./mobile_platform_label";
import { PhoneQrCard } from "./PhoneQrCard";

export function MobilePairingSection() {
  const accountId = useUserStore((state) => state.me?.id || state.accountId || "");
  const sessions = useSessionsStore((state) => state.sessions);
  const loadSessions = useSessionsStore((state) => state.load);
  const signOutSession = useSessionsStore((state) => state.signOut);

  const [code, setCode] = useState("");
  const [revokingId, setRevokingId] = useState<string | null>(null);

  useEffect(() => {
    void loadSessions();
  }, [loadSessions]);

  const handleApproveSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!isDeviceCode(code)) return;
    openDeviceApproval(code);
    setCode("");
  };

  const handleRevoke = async (id: string, name: string) => {
    setRevokingId(id);
    try {
      await signOutSession(id);
      notify({ message: `Revoked ${name || "mobile device"}.` });
    } catch (cause: unknown) {
      notify({
        message: errorText(cause) || "Could not revoke that device.",
        tone: "error",
      });
    } finally {
      setRevokingId(null);
    }
  };

  const mobileSessions = (sessions ?? []).filter(
    (session) =>
      session.client === "phone" || session.platform === "ios" || session.platform === "android",
  );

  return (
    <RowGroupStack className="gap-4">
      <PhoneQrCard accountId={accountId} />

      <Surface tone="card" edge="hairline" radius="xl" className="grid gap-3 p-4">
        <div className="flex items-center gap-2">
          <Smartphone aria-hidden="true" />
          <Text size="body" weight="semibold" tone="bright">
            Enter a code from your phone
          </Text>
        </div>
        <Text size="meta" tone="muted" wrap>
          If you chose Show code on your phone instead of scanning a QR code, enter the 8-letter
          code shown there.
        </Text>
        <form className="flex items-end gap-2" onSubmit={handleApproveSubmit}>
          <div className="min-w-0 flex-1">
            <Field label="Pairing code">
              <Input
                aria-label="Pairing code"
                value={code}
                placeholder={deviceCodePlaceholder}
                autoCapitalize="characters"
                autoCorrect="off"
                onChange={(event) => setCode(formatDeviceCode(event.target.value))}
              />
            </Field>
          </div>
          <Button type="submit" variant="secondary" disabled={!isDeviceCode(code)}>
            Approve code
          </Button>
        </form>
      </Surface>

      <Surface tone="card" edge="hairline" radius="xl" className="grid gap-3 p-4">
        <Text size="body" weight="semibold" tone="bright">
          Paired mobile devices
        </Text>
        {sessions === null ? (
          <PaneLoading inline label="Checking paired devices" />
        ) : mobileSessions.length === 0 ? (
          <Text size="meta" tone="muted" wrap>
            No phones are paired with your account yet.
          </Text>
        ) : (
          <ul className="grid gap-2">
            {mobileSessions.map((session) => (
              <Surface
                as="li"
                key={session.id}
                tone="page"
                edge="hairline"
                radius="lg"
                className="flex items-center justify-between gap-2 px-3 py-2"
              >
                <div className="flex min-w-0 flex-col">
                  <Text size="body" weight="medium" wrap>
                    {session.name || "Misty Mobile"}
                  </Text>
                  <Text size="meta" tone="muted">
                    {platformLabel(session.platform || "mobile")}
                  </Text>
                </div>
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={revokingId === session.id}
                  aria-label={`Revoke ${session.name || "Misty Mobile"}`}
                  onClick={() => void handleRevoke(session.id, session.name)}
                >
                  <Trash2 aria-hidden="true" />
                  Revoke
                </Button>
              </Surface>
            ))}
          </ul>
        )}
      </Surface>
    </RowGroupStack>
  );
}
