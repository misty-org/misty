import { isMistyCloud, useServerChoice } from "@/api/deployment/serverChoice";
import { accountAPI, SecondFactorRequired } from "@/features/account/api/api";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  Button,
  ButtonStack,
  Field,
  Input,
  Mark,
  Separator,
  Text,
  useNotice,
} from "@misty-ui/desktop";
import { openSystemExternalLink } from "@/shared/platform/openExternalLink";
import { useEffect, useRef, useState } from "react";
import { useAuth } from "@/features/account/AuthContext";
import { deliverGoogleSignInCode } from "@/features/account/google/googleSignInCode";
import {
  accountGoogleSignIn,
  accountGoogleReauthenticate,
} from "@/features/account/sessions/useAccountStore";

export default function GoogleSignInButton({
  disabled,
  onBusy,
  onSuccess,
  onError,
  onSecondFactor,
  reauthenticate,
}: {
  disabled: boolean;
  onBusy: (busy: boolean) => void;
  onSuccess: () => void;
  onError: (message: string) => void;
  onSecondFactor?: (challenge: string) => void;
  reauthenticate?: (token: string) => Promise<void>;
}) {
  const { authenticateAccount } = useAuth();
  const serverUrl = useServerChoice((state) =>
    state.choice?.mode === "server" ? state.choice.url : "",
  );
  const cloud = useServerChoice((state) => !state.loaded || isMistyCloud(state.choice));
  const [available, setAvailable] = useState(cloud);
  const [pending, setPending] = useState(false);
  const [awaitingCode, setAwaitingCode] = useState(false);
  const [code, setCode] = useState("");
  const [codeError, setCodeError] = useState("");
  const controller = useRef<AbortController | null>(null);
  useEffect(() => {
    let mounted = true;
    setAvailable(cloud);
    void accountAPI
      .googleAvailable()
      .then((result) => {
        if (mounted) setAvailable(result.enabled === true);
      })
      .catch(() => {
        if (mounted && !cloud) setAvailable(false);
      });
    return () => {
      mounted = false;
      controller.current?.abort();
    };
  }, [cloud, serverUrl]);

  function submitCode() {
    setCodeError(
      deliverGoogleSignInCode(code) ? "" : "Enter the 10-character code from your browser.",
    );
  }

  async function signIn() {
    if (controller.current) return;
    const popup = hasTauriInternals() ? null : window.open("about:blank", "_blank");
    if (!hasTauriInternals() && !popup) {
      onError("Allow popups to sign in with Google.");
      return;
    }
    if (popup) popup.opener = null;
    const operation = new AbortController();
    controller.current = operation;
    setPending(true);
    onBusy(true);
    onError("");
    try {
      const launch = async (url: string) => {
        if (popup) popup.location.replace(url);
        else await openSystemExternalLink(url);
      };
      const awaiting = () => setAwaitingCode(true);
      if (reauthenticate)
        await reauthenticate(await accountGoogleReauthenticate(launch, operation.signal, awaiting));
      else await authenticateAccount(() => accountGoogleSignIn(launch, operation.signal, awaiting));
      onSuccess();
    } catch (error) {
      if (error instanceof SecondFactorRequired && onSecondFactor) onSecondFactor(error.challenge);
      else if (!operation.signal.aborted)
        onError(
          error instanceof Error
            ? error.message
            : typeof error === "string"
              ? error
              : "Could not sign in with Google.",
        );
    } finally {
      popup?.close();
      controller.current = null;
      setAwaitingCode(false);
      setCode("");
      setCodeError("");
      setPending(false);
      onBusy(false);
    }
  }

  useNotice(Boolean(codeError), {
    message: codeError,
    tone: "error",
    onDismiss: () => setCodeError(""),
  });

  if (!available) return null;
  return (
    <div className="flex flex-col gap-4">
      <Text
        bare
        as="div"
        size="meta"
        tone="muted"
        className="flex items-center gap-3"
        aria-hidden="true"
      >
        <Separator className="flex-1" />
        or
        <Separator className="flex-1" />
      </Text>
      <ButtonStack>
        <Button
          type="button"
          variant="secondary"
          size="lg"
          icon={<Mark of="google-logo" aria-hidden />}
          disabled={disabled && !pending}
          onClick={() => (pending ? controller.current?.abort() : void signIn())}
        >
          {pending ? "Cancel Google sign-in" : "Continue with Google"}
        </Button>
      </ButtonStack>
      {pending && awaitingCode ? (
        <div className="flex flex-col gap-4">
          <Field label="Code from your browser">
            <Input
              id="google-sign-in-code"
              value={code}
              autoComplete="one-time-code"
              placeholder="ABCDE-FGHJK"
              maxLength={11}
              onChange={(event) => setCode(event.target.value)}
              onKeyDown={(event) => {
                if (event.key !== "Enter") return;
                event.preventDefault();
                submitCode();
              }}
            />
          </Field>
          <ButtonStack>
            <Button type="button" variant="secondary" size="lg" onClick={submitCode}>
              Finish signing in
            </Button>
          </ButtonStack>
        </div>
      ) : null}
    </div>
  );
}
