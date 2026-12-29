import { useState } from "react";
import { errorText } from "@/shared/lib/format";
import { serverWizard, type CheckFacts, type HostKey } from "./server_wizard";
import { useServerCheck } from "./use_server_check";

export interface ServerAddress {
  address: string;
  change: (address: string) => void;
  busy: boolean;
  /** Shown to the person the first time this computer meets the server. */
  hostKey: HostKey | null;
  trust: () => Promise<void>;
  submit: () => Promise<void>;
  problems: { what: string; fix: string }[];
  error: string;
}

/** A server's SSH address, checked over SSH before it is used. */
export function useServerAddress(
  initial: string,
  onReached: (address: string, facts: CheckFacts["server"]) => void,
): ServerAddress {
  const [address, setAddress] = useState(initial);
  const [trustError, setTrustError] = useState("");
  const { check, error, busy, run, clear } = useServerCheck("server");
  const typed = address.trim();
  const hostKey = check?.facts.hostKey ?? null;

  const submit = async () => {
    if (!typed || busy) return;
    setTrustError("");
    const answer = await run({ address: typed });
    if (answer?.ok && !answer.facts.hostKey) onReached(typed, answer.facts);
  };

  return {
    address,
    change: (next) => {
      setAddress(next);
      setTrustError("");
      clear();
    },
    busy,
    hostKey,
    trust: async () => {
      if (!hostKey) return;
      try {
        await serverWizard.trust(typed, hostKey.fingerprint);
      } catch (failure) {
        setTrustError(errorText(failure));
        return;
      }
      await submit();
    },
    submit,
    problems: hostKey ? [] : (check?.problems ?? []),
    error: trustError || error,
  };
}
