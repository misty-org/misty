import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  DOMAIN_DEVICE_CONFIRM,
  deviceConfirmSignPayload,
} from "@misty/work/devices/signedRecords";
import { notify } from "@misty-ui/desktop";
import { APIRequestError } from "@/api/client/errors";
import {
  pairVerificationDigits,
  phonePairingAPI,
  useHostsStore,
  useSessionsStore,
  type PhonePairingClaim,
  type PhonePairingOffer,
} from "@/features/account";
import { agentControlPort, signDeviceRecordWithBiometrics } from "@/shared/lib/agentControlPort";
import { errorText } from "@/shared/lib/format";

const POLL_INTERVAL_MS = 1_500;
const ROTATE_LEAD_MS = 5_000;

type EndedReason = "expired" | "superseded" | "refused";
type PendingDecision = "approve" | "reject" | null;

function decisionFromConflict(error: APIRequestError): "approved" | "refused" | null {
  try {
    const parsed = JSON.parse(error.responseText) as { decision?: unknown };
    if (parsed.decision === "approved" || parsed.decision === "refused") {
      return parsed.decision;
    }
  } catch {
    // Fall back to inverse of the clicked action.
  }
  return null;
}

/** One QR pairing offer at a time: it is made, renewed before it runs out, watched and decided. */
export function usePhonePairing(accountId: string) {
  const loadSessions = useSessionsStore((state) => state.load);
  const loadHosts = useHostsStore((state) => state.load);

  const [offer, setOffer] = useState<PhonePairingOffer | null>(null);
  const [offerDeadlineMs, setOfferDeadlineMs] = useState<number | null>(null);
  const [claim, setClaim] = useState<PhonePairingClaim | null>(null);
  const [starting, setStarting] = useState(false);
  const [mintError, setMintError] = useState("");
  const [awaitingElsewhere, setAwaitingElsewhere] = useState(false);
  const [endedReason, setEndedReason] = useState<EndedReason | null>(null);
  const [decidedElsewhere, setDecidedElsewhere] = useState<"approved" | "refused" | null>(null);
  const [approvedResult, setApprovedResult] = useState<{ confirmed: boolean } | null>(null);
  const [deciding, setDeciding] = useState<PendingDecision>(null);
  const [decisionError, setDecisionError] = useState("");
  const [nowMs, setNowMs] = useState(() => Date.now());

  const mountedRef = useRef(true);
  const mintInFlightRef = useRef(false);
  const decidingRef = useRef(false);
  const refreshTimerRef = useRef<number | null>(null);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (refreshTimerRef.current !== null) {
        window.clearTimeout(refreshTimerRef.current);
      }
    };
  }, []);

  const startOffer = useCallback(async () => {
    if (!accountId || mintInFlightRef.current) return;
    mintInFlightRef.current = true;
    decidingRef.current = false;
    setStarting(true);
    setMintError("");
    setAwaitingElsewhere(false);
    setEndedReason(null);
    setDecidedElsewhere(null);
    setApprovedResult(null);
    setDecisionError("");
    try {
      const started = await phonePairingAPI.start();
      if (!mountedRef.current) return;
      const now = Date.now();
      const ttlMs =
        typeof started.expires_in === "number" && started.expires_in > 0
          ? started.expires_in * 1_000
          : Math.max(0, Date.parse(started.expires_at) - now);
      setOffer(started);
      setOfferDeadlineMs(Number.isFinite(ttlMs) && ttlMs > 0 ? now + ttlMs : null);
      setClaim(null);
      setNowMs(now);
    } catch (cause: unknown) {
      if (!mountedRef.current) return;
      if (cause instanceof APIRequestError && cause.code === "claim_pending") {
        setOffer(null);
        setOfferDeadlineMs(null);
        setClaim(null);
        setAwaitingElsewhere(true);
      } else {
        setMintError(errorText(cause) || "Could not start a phone pairing code.");
      }
    } finally {
      mintInFlightRef.current = false;
      if (mountedRef.current) setStarting(false);
    }
  }, [accountId]);

  // Automatically mint a QR code when signed in on Pair phone.
  useEffect(() => {
    if (!accountId) {
      setOffer(null);
      setOfferDeadlineMs(null);
      setClaim(null);
      return;
    }
    void startOffer();
  }, [accountId, startOffer]);

  // Local 1s tick for QR rotation and claim countdowns.
  const activeOfferId = offer?.id ?? null;
  useEffect(() => {
    if (!activeOfferId) return;
    const timer = window.setInterval(() => {
      setNowMs(Date.now());
    }, 1_000);
    return () => window.clearInterval(timer);
  }, [activeOfferId]);

  // Auto-rotate unclaimed QR offers shortly before expiry while the window is visible.
  const shouldRotate =
    Boolean(offer) &&
    !claim &&
    !starting &&
    !approvedResult &&
    !endedReason &&
    !decidedElsewhere &&
    !awaitingElsewhere &&
    offerDeadlineMs !== null &&
    nowMs >= offerDeadlineMs - ROTATE_LEAD_MS;

  useEffect(() => {
    if (!shouldRotate) return;
    if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
    void startOffer();
  }, [shouldRotate, startOffer]);

  // Poll pairing status while waiting for a scan or while a claim awaits decision.
  useEffect(() => {
    if (!activeOfferId || approvedResult || endedReason || decidedElsewhere) return;
    let active = true;
    const controller = new AbortController();

    const poll = async () => {
      if (!active || controller.signal.aborted || decidingRef.current) return;
      if (typeof document !== "undefined" && document.visibilityState === "hidden") return;
      try {
        const status = await phonePairingAPI.status(activeOfferId, controller.signal);
        if (!active || controller.signal.aborted || decidingRef.current) return;
        if (status.state === "claimed" && status.claim) {
          setClaim(status.claim);
          setNowMs(Date.now());
          return;
        }
        if (status.state === "approved") {
          setClaim(null);
          setOffer(null);
          setDecidedElsewhere("approved");
          void loadSessions();
          void loadHosts();
          return;
        }
        if (status.state === "refused") {
          setClaim(null);
          setOffer(null);
          setEndedReason("refused");
          return;
        }
        if (status.state === "superseded") {
          setClaim(null);
          setOffer(null);
          setEndedReason("superseded");
          return;
        }
        if (status.state === "expired") {
          setClaim(null);
          setOffer(null);
          setEndedReason("expired");
        }
      } catch (cause: unknown) {
        if (!active || controller.signal.aborted) return;
        if (cause instanceof APIRequestError && cause.status === 404) {
          setClaim(null);
          setOffer(null);
          setEndedReason("expired");
        }
      }
    };

    const interval = window.setInterval(() => {
      void poll();
    }, POLL_INTERVAL_MS);
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        setNowMs(Date.now());
        void poll();
      }
    };
    document.addEventListener("visibilitychange", onVisibility);

    return () => {
      active = false;
      controller.abort();
      window.clearInterval(interval);
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [activeOfferId, approvedResult, endedReason, decidedElsewhere, loadSessions, loadHosts]);

  const matchDigits = useMemo(() => {
    if (!offer || !claim) return null;
    return pairVerificationDigits(
      offer.code,
      claim.target_device_id,
      claim.user_present_jkt,
      claim.background_jkt,
    );
  }, [offer, claim]);

  const handleDecision = async (approve: boolean) => {
    if (!offer || !claim || deciding !== null || decidingRef.current) return;
    decidingRef.current = true;
    setDeciding(approve ? "approve" : "reject");
    setDecisionError("");
    try {
      if (approve) {
        let signedNote: string | undefined;
        if (agentControlPort.maybe()) {
          const payloadJson = deviceConfirmSignPayload({
            confirmationId: claim.confirmation_id,
            targetDeviceId: claim.target_device_id,
            userPresentJkt: claim.user_present_jkt,
            backgroundJkt: claim.background_jkt,
          });
          const signed = await signDeviceRecordWithBiometrics({
            accountId,
            domain: DOMAIN_DEVICE_CONFIRM,
            payloadJson,
            version: 1,
            reason: `Approve and trust ${claim.target_name || "phone"}`,
            requireBiometric: true,
          });
          signedNote = signed.signature;
        }
        const result = await phonePairingAPI.approve(
          offer.id,
          signedNote ? { signed_note: signedNote } : {},
        );
        if (!mountedRef.current) return;
        setOffer(null);
        setClaim(null);
        setApprovedResult({ confirmed: Boolean(result.confirmed) });
        notify({
          message: result.confirmed
            ? `${claim.target_name || "Phone"} is signed in and trusted.`
            : `${claim.target_name || "Phone"} sign-in approved.`,
        });
        void loadSessions();
        void loadHosts();
        refreshTimerRef.current = window.setTimeout(() => {
          void loadSessions();
          void loadHosts();
        }, 2_000);
      } else {
        await phonePairingAPI.refuse(offer.id);
        if (!mountedRef.current) return;
        setOffer(null);
        setClaim(null);
        notify({ message: "Declined phone sign-in request." });
        void startOffer();
      }
    } catch (cause: unknown) {
      if (!mountedRef.current) return;
      if (cause instanceof APIRequestError) {
        if (cause.code === "already_decided") {
          const other = decisionFromConflict(cause) ?? (approve ? "refused" : "approved");
          setOffer(null);
          setClaim(null);
          setDecidedElsewhere(other);
          return;
        }
        if (cause.code === "pairing_expired" || cause.status === 410 || cause.status === 404) {
          setOffer(null);
          setClaim(null);
          setEndedReason("expired");
          return;
        }
      }
      setDecisionError(errorText(cause) || "Could not complete that decision. Try again.");
      decidingRef.current = false;
    } finally {
      if (mountedRef.current) setDeciding(null);
    }
  };

  return {
    offer,
    claim,
    matchDigits,
    /** When this code gives way to a new one. */
    rotatesAtMs: offerDeadlineMs !== null ? offerDeadlineMs - ROTATE_LEAD_MS : null,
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
  };
}
