import { currentAPIBase } from "@/api/deployment/serverChoice";
import { useAuth } from "@/features/account/sessions/authState";
import AuthField from "@/features/account/components/AuthField";
import { accountRedeemSetupKey } from "@/features/account/sessions/useAccountStore";
import { Button, ButtonStack } from "@misty-ui/desktop";
import { useEffect, useState, type FormEvent } from "react";
import { isSetupKey, parseServerAddress, parseSetupLink } from "./serverAddress";
import { takeSetupLink, useSetupLinkStore } from "./setupLinkStore";

export function CloudScreen(props: {
  onRedeemed: (hasPassword: boolean) => void;
  onBusy: (busy: boolean) => void;
}) {
  const { authenticateAccount, transitioning } = useAuth();
  const [opened] = useState(() => useSetupLinkStore.getState().link);
  useEffect(() => void takeSetupLink(), []);
  const [link, setLink] = useState(opened?.origin ?? "");
  const [key, setKey] = useState(opened?.setupKey ?? "");
  const [error, setError] = useState("");
  const [busy, setBusy] = useState(false);
  const parsed = parseSetupLink(link);
  const address = parsed ? null : parseServerAddress(link);
  const typedApart = Boolean(link.trim()) && !parsed && address && !("error" in address);
  const ready = Boolean(parsed) || Boolean(typedApart && isSetupKey(key));

  async function submit(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    const target =
      parsed ?? (address && !("error" in address) ? { ...address, setupKey: key.trim() } : null);
    if (!target) return;
    setError("");
    setBusy(true);
    props.onBusy(true);
    try {
      if (currentAPIBase() !== target.apiBase) {
        setError("That link is for a different Misty server.");
        return;
      }
      let provider: string | undefined;
      await authenticateAccount(async () => {
        const user = await accountRedeemSetupKey(target.setupKey);
        provider = user.provider;
        return user;
      });
      props.onRedeemed(provider !== "google");
    } catch (cause) {
      setError(cause instanceof Error ? cause.message : "That setup key didn't work.");
    } finally {
      setBusy(false);
      props.onBusy(false);
    }
  }

  const disabled = busy || transitioning;
  return (
    <form className="flex flex-col gap-4" noValidate onSubmit={(event) => void submit(event)}>
      <AuthField
        id="setup-link"
        label="Sign-in link"
        value={link}
        placeholder="https://mistysys.com/setup#server=…"
        autoComplete="off"
        error={typedApart ? undefined : error}
        disabled={disabled}
        onChange={setLink}
      />
      {typedApart ? (
        <AuthField
          id="setup-key"
          label="Setup key"
          value={key}
          placeholder="misty_setup_…"
          autoComplete="off"
          error={error}
          disabled={disabled}
          onChange={setKey}
        />
      ) : null}
      <ButtonStack>
        <Button type="submit" variant="primary" size="lg" disabled={disabled || !ready || busy}>
          Continue
        </Button>
      </ButtonStack>
    </form>
  );
}
