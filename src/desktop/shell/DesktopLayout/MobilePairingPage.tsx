import { useEffect, useState, type FormEvent } from "react";
import { QrCode as QrCodeIcon, Smartphone, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Field,
  FramedBar,
  FramedPage,
  Input,
  PaneLoading,
  QrCode,
  RowGroupStack,
  Text,
  notify,
} from "@misty/ui";
import {
  deviceCodePlaceholder,
  deviceSignInAPI,
  formatDeviceCode,
  isDeviceCode,
  openDeviceApproval,
  useSessionsStore,
  type DeviceSignInStart,
} from "@/features/account";

export function MobilePairingPage() {
  const sessions = useSessionsStore((state) => state.sessions);
  const loadSessions = useSessionsStore((state) => state.load);
  const signOutSession = useSessionsStore((state) => state.signOut);
  const [code, setCode] = useState("");
  const [pairing, setPairing] = useState<DeviceSignInStart | null>(null);
  const [starting, setStarting] = useState(false);
  const [pairingNote, setPairingNote] = useState("");
  const [revokingId, setRevokingId] = useState<string | null>(null);

  useEffect(() => {
    void loadSessions();
  }, [loadSessions]);

  useEffect(() => {
    if (!pairing) return;
    const controller = new AbortController();
    void deviceSignInAPI
      .wait(pairing.id, controller.signal)
      .then((result) => {
        if (controller.signal.aborted) return;
        setPairing(null);
        if (result.status === "approved") {
          setPairingNote("Phone paired. Refreshing your device list.");
          notify({ message: "Phone paired with your account." });
          void loadSessions();
        } else if (result.status === "refused") {
          setPairingNote("That pairing request was declined.");
        } else {
          setPairingNote("That pairing code expired. Generate a new one to try again.");
        }
      })
      .catch(() => {
        if (!controller.signal.aborted) {
          setPairing(null);
          setPairingNote("Could not complete pairing. Try generating a new code.");
        }
      });
    return () => controller.abort();
  }, [pairing, loadSessions]);

  const handleApproveSubmit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!isDeviceCode(code)) return;
    openDeviceApproval(code);
    setCode("");
  };

  const handleGenerateCode = async () => {
    setStarting(true);
    setPairingNote("");
    try {
      const started = await deviceSignInAPI.start({ name: "Misty Mobile", client: "mobile" });
      setPairing(started);
    } catch (cause: unknown) {
      setPairingNote(
        cause instanceof Error && cause.message
          ? cause.message
          : "Could not start a mobile pairing session.",
      );
    } finally {
      setStarting(false);
    }
  };

  const handleRevoke = async (id: string, name: string) => {
    setRevokingId(id);
    try {
      await signOutSession(id);
      notify({ message: `Revoked ${name || "mobile device"}.` });
    } catch (cause: unknown) {
      notify({
        message:
          cause instanceof Error && cause.message ? cause.message : "Could not revoke that device.",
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
    <FramedPage
      toolbar={
        <FramedBar
          start={
            <div className="flex items-center gap-2">
              <Text as="h1" size="control" weight="semibold" tone="bright">
                Mobile
              </Text>
              <Badge>Companion</Badge>
            </div>
          }
        />
      }
    >
      <div className="mx-auto flex w-full max-w-2xl flex-col gap-6 p-6">
        <RowGroupStack className="gap-4">
          <div className="flex flex-col gap-3 rounded-lg border border-edge bg-surface-subtle/30 p-4">
            <div className="flex items-center gap-2">
              <Smartphone aria-hidden="true" />
              <Text size="body" weight="semibold">
                Approve a phone pairing code
              </Text>
            </div>
            <Text size="meta" tone="muted" wrap>
              Open Misty on your phone, choose Pair with desktop, and enter the 8-letter code shown
              there.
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
              <Button type="submit" variant="primary" size="sm" disabled={!isDeviceCode(code)}>
                Approve code
              </Button>
            </form>
          </div>

          <div className="flex flex-col gap-3 rounded-lg border border-edge bg-surface-subtle/30 p-4">
            <div className="flex items-center justify-between gap-2">
              <div className="flex items-center gap-2">
                <QrCodeIcon aria-hidden="true" />
                <Text size="body" weight="semibold">
                  Show pairing QR code
                </Text>
              </div>
              {pairing ? (
                <Button size="sm" variant="secondary" onClick={() => setPairing(null)}>
                  Cancel
                </Button>
              ) : (
                <Button
                  size="sm"
                  variant="secondary"
                  disabled={starting}
                  onClick={() => void handleGenerateCode()}
                >
                  Generate pairing code
                </Button>
              )}
            </div>
            <Text size="meta" tone="muted" wrap>
              Generate a short-lived QR code and verification code to sign in a companion device.
            </Text>
            {starting ? <PaneLoading inline label="Starting pairing session" /> : null}
            {pairing ? (
              <div className="flex flex-col items-center gap-3 rounded-lg border border-edge bg-surface p-4">
                <QrCode value={pairing.verification_url} label="Scan from Misty Mobile" />
                <Text size="body" weight="semibold">
                  {pairing.user_code}
                </Text>
                <Text size="meta" tone="muted" wrap>
                  Open {pairing.verification_url} on your phone or enter {pairing.user_code}.
                </Text>
              </div>
            ) : null}
            {pairingNote ? (
              <Text size="meta" tone="muted" wrap>
                {pairingNote}
              </Text>
            ) : null}
          </div>

          <div className="flex flex-col gap-3 rounded-lg border border-edge bg-surface-subtle/30 p-4">
            <Text size="body" weight="semibold">
              Paired mobile devices
            </Text>
            {sessions === null ? (
              <PaneLoading inline label="Checking paired devices" />
            ) : mobileSessions.length === 0 ? (
              <Text size="meta" tone="muted" wrap>
                No phones are paired with your account yet.
              </Text>
            ) : (
              <ul className="flex flex-col gap-2">
                {mobileSessions.map((session) => (
                  <li
                    key={session.id}
                    className="flex items-center justify-between gap-2 rounded-lg border border-edge bg-surface px-3 py-2"
                  >
                    <div className="flex min-w-0 flex-col">
                      <Text size="body" weight="medium" wrap>
                        {session.name || "Misty Mobile"}
                      </Text>
                      <Text size="meta" tone="muted">
                        {session.platform || "mobile"}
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
                  </li>
                ))}
              </ul>
            )}
          </div>
        </RowGroupStack>
      </div>
    </FramedPage>
  );
}
