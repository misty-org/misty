import { AlertTriangle, Check, QrCode as QrCodeIcon, RefreshCw, Smartphone } from "lucide-react";
import {
  Button,
  ButtonStack,
  CopyButton,
  FieldError,
  PaneLoading,
  QrCode,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { platformLabel } from "./mobilePlatformLabel";
import { usePhonePairing } from "./usePhonePairing";

function formatCountdown(remainingMs: number): string {
  const totalSeconds = Math.max(0, Math.ceil(remainingMs / 1_000));
  const minutes = Math.floor(totalSeconds / 60);
  const seconds = totalSeconds % 60;
  return minutes > 0 ? `${minutes}:${String(seconds).padStart(2, "0")}` : `${seconds}s`;
}

/** The QR code a phone scans to sign in, and the question once one has. */
export function PhoneQrCard({ accountId }: { accountId: string }) {
  const {
    offer,
    claim,
    matchDigits,
    rotatesAtMs,
    nowMs,
    starting,
    mintError,
    awaitingElsewhere,
    endedReason,
    decidedElsewhere,
    approvedResult,
    deciding,
    decisionError,
    startOffer,
    handleDecision,
  } = usePhonePairing(accountId);

  const claimExpiresAtMs = claim ? Date.parse(claim.claim_expires_at) : Number.NaN;
  const offerRemaining =
    rotatesAtMs !== null ? formatCountdown(Math.max(0, rotatesAtMs - nowMs)) : "";
  const claimRemaining = Number.isFinite(claimExpiresAtMs)
    ? formatCountdown(Math.max(0, claimExpiresAtMs - nowMs))
    : "";

  return (
    <Surface tone="card" edge="hairline" radius="xl" className="grid gap-4 p-4">
      <div className="flex items-center justify-between gap-2">
        <div className="flex items-center gap-2">
          <QrCodeIcon aria-hidden="true" />
          <Text size="body" weight="semibold" tone="bright">
            Link phone by QR code
          </Text>
        </div>
        {offer && !claim && !approvedResult ? (
          <Button size="sm" variant="quiet" disabled={starting} onClick={() => void startOffer()}>
            <RefreshCw aria-hidden="true" />
            New code
          </Button>
        ) : null}
      </div>

      {!accountId ? (
        <Text size="meta" tone="muted" wrap>
          Sign in on this computer first to link a phone.
        </Text>
      ) : claim && matchDigits ? (
        <Surface
          tone="page"
          edge="hairline"
          state="waiting"
          radius="lg"
          className="grid justify-items-center gap-4 p-4 text-center"
        >
          <div role="status" aria-live="polite" className="grid justify-items-center gap-2">
            <Text size="body" weight="semibold" tone="bright" wrap>
              Does your phone show this number?
            </Text>
            <Surface tone="well" radius="lg" className="px-6 py-3">
              <Text
                size="display"
                weight="semibold"
                tone="bright"
                className="tabular-nums tracking-wider"
              >
                {matchDigits}
              </Text>
            </Surface>
            <Text size="meta" tone="muted" wrap>
              Sign-in request from {claim.target_name || "Phone"},{" "}
              {platformLabel(claim.target_platform)}.
            </Text>
            <Text size="meta" tone="muted" wrap>
              Approve only if the two digits match your phone and you just scanned this code
              yourself.
            </Text>
          </div>
          {claimRemaining ? (
            <Text size="caption" tone="muted" className="tabular-nums">
              Expires in {claimRemaining}
            </Text>
          ) : null}
          <FieldError message={decisionError} />
          <ButtonStack row>
            <Button
              variant="secondary"
              disabled={deciding !== null}
              onClick={() => void handleDecision(false)}
            >
              Reject
            </Button>
            <Button
              variant="primary"
              disabled={deciding !== null}
              onClick={() => void handleDecision(true)}
            >
              Approve
            </Button>
          </ButtonStack>
        </Surface>
      ) : approvedResult ? (
        <Surface
          tone="page"
          edge="hairline"
          radius="lg"
          className="grid justify-items-center gap-3 p-4 text-center"
        >
          <Check aria-hidden="true" />
          <Text size="body" weight="semibold" tone="bright" wrap>
            {approvedResult.confirmed ? "Phone approved and trusted" : "Phone sign-in approved"}
          </Text>
          <Text size="meta" tone="muted" wrap>
            {approvedResult.confirmed
              ? "Your phone is finishing sign-in now."
              : "Your phone is signing in and will ask for confirmation on a trusted device."}
          </Text>
          <Button variant="secondary" disabled={starting} onClick={() => void startOffer()}>
            Link another phone
          </Button>
        </Surface>
      ) : decidedElsewhere ? (
        <Surface
          tone="page"
          edge="hairline"
          radius="lg"
          className="grid justify-items-center gap-3 p-4 text-center"
        >
          <Smartphone aria-hidden="true" />
          <Text size="body" weight="medium" tone="bright" wrap>
            {decidedElsewhere === "approved"
              ? "This request was already approved on another device."
              : "This request was already declined on another device."}
          </Text>
          <Text size="meta" tone="muted" wrap>
            {decidedElsewhere === "approved"
              ? "That phone is signing in now."
              : "No phone was signed in."}
          </Text>
          <Button variant="secondary" disabled={starting} onClick={() => void startOffer()}>
            Show a new code
          </Button>
        </Surface>
      ) : awaitingElsewhere ? (
        <Surface
          tone="page"
          edge="hairline"
          radius="lg"
          className="grid justify-items-center gap-3 p-4 text-center"
        >
          <AlertTriangle aria-hidden="true" />
          <Text size="body" weight="medium" tone="bright" wrap>
            A phone is waiting for approval in another window or device.
          </Text>
          <Text size="meta" tone="muted" wrap>
            Approve or reject it there first, then show a new code here.
          </Text>
          <Button variant="secondary" disabled={starting} onClick={() => void startOffer()}>
            Check again
          </Button>
        </Surface>
      ) : endedReason ? (
        <Surface
          tone="page"
          edge="hairline"
          radius="lg"
          className="grid justify-items-center gap-3 p-4 text-center"
        >
          <QrCodeIcon aria-hidden="true" />
          <Text size="body" weight="medium" tone="bright" wrap>
            {endedReason === "superseded"
              ? "This code is no longer active."
              : endedReason === "refused"
                ? "This sign-in request was declined."
                : "This pairing code expired."}
          </Text>
          <Text size="meta" tone="muted" wrap>
            {endedReason === "superseded"
              ? "Another window or device created a newer pairing code."
              : endedReason === "refused"
                ? "No phone was signed in."
                : "No approval was given in time. Show a new code to try again."}
          </Text>
          <Button variant="secondary" disabled={starting} onClick={() => void startOffer()}>
            Show a new code
          </Button>
        </Surface>
      ) : mintError ? (
        <Surface
          tone="page"
          edge="hairline"
          radius="lg"
          className="grid justify-items-center gap-3 p-4 text-center"
        >
          <FieldError message={mintError} />
          <Button variant="secondary" disabled={starting} onClick={() => void startOffer()}>
            Try again
          </Button>
        </Surface>
      ) : offer ? (
        <Surface
          tone="page"
          edge="hairline"
          radius="lg"
          className="grid justify-items-center gap-3 p-4 text-center"
        >
          <QrCode value={offer.pairing_url} label="Scan from Misty Mobile" />
          <Text size="meta" tone="muted" wrap>
            In Misty on your phone, tap Sign in with your computer and scan this QR code, or enter
            this code:
          </Text>
          <Surface tone="well" radius="lg" className="flex items-center gap-2 px-3 py-2">
            <Text size="title" weight="semibold" tone="bright" className="tracking-wider">
              {offer.code}
            </Text>
            <CopyButton value={offer.code} label="Copy pairing code" />
          </Surface>
          {offerRemaining ? (
            <Text size="caption" tone="muted" className="tabular-nums">
              New code in {offerRemaining}
            </Text>
          ) : null}
        </Surface>
      ) : (
        <PaneLoading inline label="Preparing pairing code" />
      )}
    </Surface>
  );
}
