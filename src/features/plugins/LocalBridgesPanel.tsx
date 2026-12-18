import { useEffect, useState } from "react";
import { Badge, Button, Input, Surface, Switch, Text, notify } from "@misty/ui";
import { confirmAction } from "@/shared/lib/confirm_action";
import { invoke } from "@/shared/platform/native_invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { disconnectTwilioByo, getTwilioByoStatus, saveTwilioByoCredentials } from "./phone_adapter";

const IMESSAGE_OPT_IN_KEY = "misty.plugins.imessage.opt_in";

interface IMessageStatus {
  supported: boolean;
  dbExists: boolean;
  fullDiskAccess: boolean;
  message: string;
}

interface IMessageRow {
  id: number;
  handle: string;
  text: string;
  isFromMe: boolean;
}

function readOptIn(): boolean {
  if (typeof localStorage === "undefined") return false;
  return localStorage.getItem(IMESSAGE_OPT_IN_KEY) === "1";
}

export function LocalBridgesPanel() {
  const desktop = hasTauriInternals();
  const [imessageEnabled, setImessageEnabled] = useState(readOptIn);
  const [imessageStatus, setImessageStatus] = useState<IMessageStatus | null>(null);
  const [messages, setMessages] = useState<IMessageRow[]>([]);
  const [recipient, setRecipient] = useState("");
  const [draftBody, setDraftBody] = useState("");
  const [imessageError, setImessageError] = useState("");
  const [imessageBusy, setImessageBusy] = useState(false);

  const [twilioSid, setTwilioSid] = useState("");
  const [twilioToken, setTwilioToken] = useState("");
  const [twilioFrom, setTwilioFrom] = useState("");
  const [twilioStored, setTwilioStored] = useState(false);
  const [twilioError, setTwilioError] = useState("");
  const [twilioBusy, setTwilioBusy] = useState(false);

  useEffect(() => {
    if (!desktop) return;
    let active = true;
    void getTwilioByoStatus()
      .then((res) => {
        if (active) setTwilioStored(Boolean(res?.connected));
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [desktop]);

  useEffect(() => {
    if (!imessageEnabled || !desktop) {
      setImessageStatus(null);
      return;
    }
    let active = true;
    void invoke<IMessageStatus>("ext_imessage_status")
      .then((status) => {
        if (active) setImessageStatus(status);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, [imessageEnabled, desktop]);

  const toggleImessage = (checked: boolean) => {
    setImessageEnabled(checked);
    if (typeof localStorage !== "undefined") {
      localStorage.setItem(IMESSAGE_OPT_IN_KEY, checked ? "1" : "0");
    }
  };

  const loadRecentMessages = async () => {
    setImessageBusy(true);
    setImessageError("");
    try {
      const res = await invoke<{ messages?: IMessageRow[] }>("ext_imessage_recent", { limit: 20 });
      setMessages(Array.isArray(res?.messages) ? res.messages : []);
    } catch (cause) {
      setImessageError(cause instanceof Error ? cause.message : "Could not read recent messages.");
    } finally {
      setImessageBusy(false);
    }
  };

  const sendDraft = async () => {
    const target = recipient.trim();
    const text = draftBody.trim();
    if (!target || !text) return;
    const ok = await confirmAction(`Send iMessage to ${target}: "${text.slice(0, 120)}"?`);
    if (!ok) return;
    setImessageBusy(true);
    setImessageError("");
    try {
      await invoke("ext_imessage_send_draft", { recipient: target, body: text, confirmed: true });
      setDraftBody("");
      notify({ message: `Sent iMessage draft to ${target}.` });
    } catch (cause) {
      setImessageError(cause instanceof Error ? cause.message : "Could not send iMessage draft.");
    } finally {
      setImessageBusy(false);
    }
  };

  const saveTwilio = async () => {
    setTwilioBusy(true);
    setTwilioError("");
    try {
      const status = await saveTwilioByoCredentials({
        accountSid: twilioSid,
        authToken: twilioToken,
        fromNumber: twilioFrom,
      });
      setTwilioStored(Boolean(status?.connected));
      setTwilioSid("");
      setTwilioToken("");
      notify({ message: "Saved Twilio BYO credentials in your OS keyring." });
    } catch (cause) {
      setTwilioError(cause instanceof Error ? cause.message : "Could not save Twilio credentials.");
    } finally {
      setTwilioBusy(false);
    }
  };

  const removeTwilio = async () => {
    setTwilioBusy(true);
    setTwilioError("");
    try {
      await disconnectTwilioByo();
      setTwilioStored(false);
      notify({ message: "Removed Twilio BYO credentials from your OS keyring." });
    } catch (cause) {
      setTwilioError(
        cause instanceof Error ? cause.message : "Could not remove Twilio credentials.",
      );
    } finally {
      setTwilioBusy(false);
    }
  };

  return (
    <div className="grid grid-cols-1 gap-3 lg:grid-cols-2">
      <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-2.5 p-4">
        <div className="flex items-center justify-between gap-2">
          <Text size="body" weight="semibold" tone="bright">
            macOS iMessage bridge
          </Text>
          <Switch
            aria-label="Enable macOS iMessage bridge"
            checked={imessageEnabled}
            onCheckedChange={toggleImessage}
          />
        </div>
        <Text size="meta" tone="muted" wrap>
          Opt-in local bridge with read-only chat.db access and draft-and-confirm AppleScript
          sending.
        </Text>
        {imessageEnabled ? (
          <>
            {imessageStatus ? (
              <Text size="meta" tone="muted" wrap>
                {imessageStatus.message}
              </Text>
            ) : null}
            <div className="flex flex-col gap-2">
              <Input
                aria-label="iMessage recipient"
                placeholder="Recipient (+15551234567 or Apple ID)"
                value={recipient}
                onChange={(event) => setRecipient(event.target.value)}
                disabled={imessageBusy}
              />
              <Input
                aria-label="iMessage draft"
                placeholder="Draft message to review before sending"
                value={draftBody}
                onChange={(event) => setDraftBody(event.target.value)}
                disabled={imessageBusy}
              />
            </div>
            {imessageError ? (
              <Text size="meta" tone="danger" role="alert">
                {imessageError}
              </Text>
            ) : null}
            <div className="flex items-center gap-2 pt-1">
              <Button
                size="sm"
                variant="secondary"
                disabled={imessageBusy || !recipient.trim() || !draftBody.trim()}
                onClick={() => void sendDraft()}
              >
                Review and send
              </Button>
              <Button
                size="sm"
                variant="quiet"
                disabled={imessageBusy}
                onClick={() => void loadRecentMessages()}
              >
                Load recent
              </Button>
            </div>
            {messages.length > 0 ? (
              <div className="flex max-h-32 flex-col gap-1 overflow-y-auto pt-1">
                {messages.map((row) => (
                  <Text key={row.id} size="meta" tone="muted" wrap>
                    {`${row.isFromMe ? "You" : row.handle || "Contact"}: ${row.text}`}
                  </Text>
                ))}
              </div>
            ) : null}
          </>
        ) : null}
      </Surface>

      <Surface tone="card" edge="hairline" radius="lg" className="flex flex-col gap-2.5 p-4">
        <div className="flex items-center justify-between gap-2">
          <Text size="body" weight="semibold" tone="bright">
            Twilio / VoIP phone (BYO)
          </Text>
          <Badge tone={twilioStored ? "green" : undefined}>
            {twilioStored ? "Keyring" : "BYO credentials"}
          </Badge>
        </div>
        <Text size="meta" tone="muted" wrap>
          Bring your own Twilio Account SID and Auth Token for SMS and VoIP callbacks, stored in
          your OS keyring.
        </Text>
        <Input
          aria-label="Twilio Account SID"
          placeholder="ACxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx"
          value={twilioSid}
          onChange={(event) => setTwilioSid(event.target.value)}
          disabled={twilioBusy}
        />
        <Input
          type="password"
          aria-label="Twilio Auth Token"
          placeholder="Twilio Auth Token"
          value={twilioToken}
          onChange={(event) => setTwilioToken(event.target.value)}
          disabled={twilioBusy}
        />
        <Input
          aria-label="Twilio From number"
          placeholder="+15551234567"
          value={twilioFrom}
          onChange={(event) => setTwilioFrom(event.target.value)}
          disabled={twilioBusy}
        />
        {twilioError ? (
          <Text size="meta" tone="danger" role="alert">
            {twilioError}
          </Text>
        ) : null}
        <div className="mt-auto flex items-center gap-2 pt-1">
          <Button
            size="sm"
            variant="secondary"
            disabled={twilioBusy || !twilioSid.trim() || !twilioToken.trim() || !twilioFrom.trim()}
            onClick={() => void saveTwilio()}
          >
            Save credentials
          </Button>
          {twilioStored ? (
            <Button
              size="sm"
              variant="quiet"
              disabled={twilioBusy}
              onClick={() => void removeTwilio()}
            >
              Disconnect
            </Button>
          ) : null}
        </div>
      </Surface>
    </div>
  );
}
