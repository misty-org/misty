import { lazyPart } from "@shared/lib/LazyPart";
import { openExternalLink } from "@shared/platform/openExternalLink";
import { useState } from "react";
import {
  ENGINE_DOCS_URLS,
  ENGINE_NAMES,
  type EngineId,
} from "@features/agents/engine-config/channels";
import { SignInButton } from "@features/agents/engine-config/clis";
import { Button, notify } from "@misty-ui/desktop";
import type { EngineSetupState, useEngineReadiness } from "./engineReadiness";

const SignInDialog = lazyPart(() =>
  import("@features/agents/engine-config/clis/SignInDialog").then((module) => module.SignInDialog),
);

export function EngineNextStep({
  engine,
  view,
  state,
}: {
  engine: EngineId;
  view: ReturnType<typeof useEngineReadiness>["view"];
  state: EngineSetupState;
}) {
  const [signingIn, setSigningIn] = useState<{ provider?: string } | null>(null);
  const name = ENGINE_NAMES[engine] ?? engine;
  return (
    <>
      {state === "failed" ? (
        <Button disabled={view.loading} onClick={view.refresh}>
          Check again
        </Button>
      ) : state === "get" ? (
        <Button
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
        <SignInButton label={`Sign in to ${name}`} onSignIn={setSigningIn} />
      ) : null}
      <SignInDialog
        request={signingIn ? { engine, ...signingIn } : null}
        onFinished={() => view.refresh()}
        onClose={() => {
          setSigningIn(null);
          view.refresh();
        }}
      />
    </>
  );
}
