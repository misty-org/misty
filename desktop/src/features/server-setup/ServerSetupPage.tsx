import { useEffect, useState } from "react";
import { useLocation, useNavigate } from "react-router-dom";
import { RotateCcw } from "lucide-react";
import {
  Button,
  Field,
  Input,
  ListCard,
  ListRow,
  MenuItem,
  notify,
  PaneLoading,
  StepPage,
} from "@misty-ui/desktop";
import { chooseServer, isMistyCloud, useServerChoice } from "@/api/deployment/serverChoice";
import { serverHost, useFinishSignIn } from "@/features/account";
import { errorText } from "@/shared/lib/format";
import { routes } from "@/shell/routes";
import { findServer } from "./api/findServer";
import { OwnerAccount } from "./OwnerAccount";
import { Problems } from "./Problems";
import { ServerSetup } from "./ServerSetup";
import { setupName, setupPlace, unfinishedSetup } from "./setupSteps";
import { useServerWizardStore } from "./useServerWizardStore";

type View = { at: "choose" | "address" | "setup" } | { at: "owner"; apiBase: string };

/** Misty's own server first, then a server that already runs, then setting one up. */
function ChooseServer({
  onBack,
  onMisty,
  onAddress,
  onSetup,
}: {
  onBack: () => void;
  onMisty: () => void;
  onAddress: () => void;
  onSetup: () => void;
}) {
  const choice = useServerChoice((state) => state.choice);
  const { info, load, forget } = useServerWizardStore();
  useEffect(() => void load(), [load]);
  const left = unfinishedSetup(info?.saved ?? []);
  const now = choice?.mode === "server" && !isMistyCloud(choice) ? serverHost(choice.url) : "";
  return (
    <StepPage
      wide
      onBack={onBack}
      title="Choose a server"
      line="It keeps your Spaces, messages and files. Your agents always run on your own computers."
      foot={now ? `This computer uses ${now} now.` : undefined}
    >
      <ListCard aria-label="Servers">
        <li>
          <ListRow
            label="Misty’s server"
            description="Ready now, with nothing to set up"
            onOpen={onMisty}
          />
        </li>
        <li>
          <ListRow
            label="A server that already runs"
            description="Type its address"
            onOpen={onAddress}
          />
        </li>
        <li>
          {left && left.step !== "start" ? (
            <ListRow
              label={`Go on with ${setupName(left)}`}
              description={setupPlace(left)}
              onOpen={onSetup}
              menu={
                <MenuItem
                  icon={RotateCcw}
                  label="Start over"
                  onSelect={() =>
                    void forget(left.address).catch((failure: unknown) =>
                      notify({ message: errorText(failure), tone: "error" }),
                    )
                  }
                />
              }
            />
          ) : (
            <ListRow
              label="Set up my own server"
              description="Misty takes you through it"
              onOpen={onSetup}
            />
          )}
        </li>
      </ListCard>
    </StepPage>
  );
}

function ServerAddressPage({
  onBack,
  onFound,
  onUnowned,
}: {
  onBack: () => void;
  onFound: () => void;
  onUnowned: (apiBase: string) => void;
}) {
  const [address, setAddress] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const submit = async () => {
    if (busy || !address.trim()) return;
    setBusy(true);
    setError("");
    try {
      const { apiBase, server } = await findServer(address);
      if (server.has_owner === false) {
        onUnowned(apiBase);
        return;
      }
      await chooseServer(apiBase);
      onFound();
    } catch (failure) {
      setError(errorText(failure));
    } finally {
      setBusy(false);
    }
  };
  return (
    <StepPage
      wide
      onBack={onBack}
      title="Use your own server"
      line="Whoever runs the server can tell you its address."
      actions={
        <Button
          variant="primary"
          size="lg"
          disabled={busy || !address.trim()}
          onClick={() => void submit()}
        >
          Continue
        </Button>
      }
    >
      <form
        noValidate
        onSubmit={(event) => {
          event.preventDefault();
          void submit();
        }}
      >
        <Field label="Address">
          <Input
            value={address}
            placeholder="misty.example.com"
            autoComplete="off"
            autoCapitalize="none"
            autoCorrect="off"
            spellCheck={false}
            autoFocus
            disabled={busy}
            onChange={(event) => {
              setAddress(event.target.value);
              setError("");
            }}
          />
        </Field>
      </form>
      {busy ? <PaneLoading row label="Looking for the server" /> : null}
      <Problems error={error} />
    </StepPage>
  );
}

/** Where "Use my own server" leads before anyone has signed in. */
export function ServerSetupPage() {
  const navigate = useNavigate();
  const location = useLocation();
  const goOn = Boolean((location.state as { setup?: boolean } | null)?.setup);
  const [view, setView] = useState<View>({ at: goOn ? "setup" : "choose" });
  const owned = useFinishSignIn(routes.build, true);
  const choose = () => setView({ at: "choose" });
  const pickMisty = () =>
    void chooseServer(null).then(
      () => navigate(routes.welcome, { replace: true }),
      (failure: unknown) => notify({ message: errorText(failure), tone: "error" }),
    );

  if (view.at === "setup")
    return <ServerSetup onLeave={choose} onOwned={owned} onUseMisty={pickMisty} />;
  if (view.at === "address")
    return (
      <ServerAddressPage
        onBack={choose}
        onFound={() => navigate(routes.signIn, { replace: true })}
        onUnowned={(apiBase) => setView({ at: "owner", apiBase })}
      />
    );
  if (view.at === "owner")
    return (
      <StepPage
        wide
        onBack={() => setView({ at: "address" })}
        title="Is this server yours?"
        line={`Nobody owns ${serverHost(view.apiBase)} yet. Whoever installed it proves it with a code from the server.`}
      >
        <OwnerAccount apiBase={view.apiBase} address="" onOwned={owned} />
      </StepPage>
    );
  return (
    <ChooseServer
      onBack={() => navigate(routes.welcome)}
      onMisty={pickMisty}
      onAddress={() => setView({ at: "address" })}
      onSetup={() => setView({ at: "setup" })}
    />
  );
}
