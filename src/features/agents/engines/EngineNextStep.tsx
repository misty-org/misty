import { openExternalLink } from "@/shared/platform/open_external_link";
import { useState } from "react";
import { ENGINE_DOCS_URLS, ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import {
  CliUpdateDialog,
  SignInButton,
  SignInDialog,
  useCliUpdateFlow,
} from "@/features/engine-config/clis";
import { Button, notify } from "@misty/ui";
import type { EngineSetupState, useEngineReadiness } from "./engine_readiness";

export function EngineNextStep({
  engine,
  view,
  state,
  size,
}: {
  engine: EngineId;
  view: ReturnType<typeof useEngineReadiness>["view"];
  state: EngineSetupState;
  size?: "sm" | "md";
}) {
  const flow = useCliUpdateFlow(engine);
  const [signingIn, setSigningIn] = useState<{ provider?: string } | null>(null);
  const name = ENGINE_NAMES[engine] ?? engine;
  return (
    <>
      {state === "failed" ? (
        <Button size={size} disabled={view.loading} onClick={view.refresh}>
          Check again
        </Button>
      ) : state === "install" ? (
        <Button
          size={size}
          disabled={view.updating}
          aria-label={`Install ${name}`}
          onClick={() => void flow.begin()}
        >
          Install
        </Button>
      ) : state === "get" ? (
        <Button
          size={size}
          aria-label={`Get ${name}`}
          onClick={() =>
            void openExternalLink(ENGINE_DOCS_URLS[engine]).catch(() =>
              notify({ message: "Couldn't open the link. Try again.", tone: "error" }),
            )
          }
        >
          Get it
        </Button>
      ) : state === "sign-in" ? (
        <SignInButton size={size} label={`Sign in to ${name}`} onSignIn={setSigningIn} />
      ) : null}
      <CliUpdateDialog engine={engine} flow={flow} plain />
      <SignInDialog
        request={signingIn ? { engine, ...signingIn } : null}
        onClose={() => {
          setSigningIn(null);
          view.refresh();
        }}
      />
    </>
  );
}
