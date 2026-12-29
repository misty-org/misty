import { useEffect, useState } from "react";
import { RefreshCw } from "lucide-react";
import { Button, PaneLoading, SettingsSection } from "@misty/ui";
import { readServerStatus, type ServerStatus } from "@misty/work/account/server_info";
import { useCachedResource } from "@/api/cache/cached_resource";
import { APIRequestError } from "@/api/client/errors";
import { apiRequest } from "@/api/client/request";
import { isMistyCloud, useServerChoice } from "@/api/deployment/server_choice";
import { accountAPI, serverHost, ServerSection, useAuth } from "@/features/account";
import {
  ActionProgress,
  ConnectServer,
  GoogleSignInDialog,
  reachableServer,
  ServerSetup,
  setupName,
  setupPlace,
  unfinishedSetup,
  useServerActionStore,
  useServerWizardStore,
} from "@/features/server-setup";
import { DesktopSettingsRow as Row, useSettingsSectionAction } from "@/features/settings";
import type { HubSection as HubSectionId } from "@/shared/lib/hub_route";
import { errorText } from "@/shared/lib/format";
import { HubColumn, HubSection } from "./HubColumn";
import { ServerSshRows, ServerStatusRows, type ServerReach } from "./ServerRows";

/** Only the owner may read how the server is doing, so a refusal means somebody else owns it. */
async function readOwnStatus(): Promise<{ status: ServerStatus | null }> {
  try {
    return { status: await readServerStatus(apiRequest) };
  } catch (error) {
    if (error instanceof APIRequestError && (error.status === 403 || error.status === 404))
      return { status: null };
    throw error;
  }
}

function Refresh({ disabled, onSelect }: { disabled: boolean; onSelect: () => void }) {
  useSettingsSectionAction({ icon: RefreshCw, label: "Refresh server", disabled, onSelect });
  return null;
}

function GoogleRow({ reach, apiBase }: { reach: ServerReach; apiBase: string }) {
  const [open, setOpen] = useState(false);
  const server = useCachedResource(`server-capabilities:${apiBase}`, accountAPI.serverCapabilities);
  if (server.data?.google_sign_in !== false) return null;
  return (
    <>
      <Row
        label="Google sign-in"
        description="People sign in with an email and password. You can add Google too."
      >
        <Button variant="secondary" onClick={() => setOpen(true)}>
          Add
        </Button>
      </Row>
      {open ? (
        <GoogleSignInDialog
          address={reach.address}
          apiBase={apiBase}
          onClose={(added) => {
            setOpen(false);
            if (added) void server.reload();
          }}
        />
      ) : null}
    </>
  );
}

/** The server this app is on, and the way to one of your own. */
export function HubServer({ at }: { at?: HubSectionId }) {
  const { user } = useAuth();
  const choice = useServerChoice((state) => state.choice);
  const { info, load } = useServerWizardStore();
  const [settingUp, setSettingUp] = useState(false);
  useEffect(() => void load(), [load]);

  const cloud = isMistyCloud(choice);
  const apiBase = choice?.mode === "server" ? choice.url : "";
  const hostname = serverHost(apiBase);
  const own = useCachedResource(
    user && apiBase ? `server-status:${apiBase}:${user.id}` : null,
    readOwnStatus,
  );
  const status = own.data?.status;
  const saved = info?.saved ?? [];
  const reached = reachableServer(saved, hostname);
  const reach = reached && { address: reached.address, onChanged: () => void own.reload() };
  const run = useServerActionStore((state) => (reached ? state.runs[reached.address] : undefined));
  const left = unfinishedSetup(saved);

  if (settingUp)
    return (
      <div className="min-h-0 flex-1">
        <ServerSetup
          onLeave={() => setSettingUp(false)}
          onOwned={() => {
            setSettingUp(false);
            void own.reload();
          }}
        />
      </div>
    );

  const down = Boolean(own.error);
  return (
    <HubColumn at={at}>
      <HubSection id="server" title="This server">
        {user ? <Refresh disabled={own.refreshing} onSelect={() => void own.reload()} /> : null}
        <ServerSection />
        {own.loading ? <PaneLoading row label="Checking the server" /> : null}
        {down ? (
          <Row label="The server didn’t answer" description={errorText(own.error)}>
            {null}
          </Row>
        ) : null}
        {down && reach ? (
          <ServerSshRows reach={reach} />
        ) : status ? (
          <ServerStatusRows status={status} reach={reach} />
        ) : own.data && !down ? (
          <Row
            label="Updates and backups"
            description={cloud ? "Misty looks after them." : "The server’s owner looks after them."}
          >
            {null}
          </Row>
        ) : null}
        {status && reach && !down ? <GoogleRow reach={reach} apiBase={apiBase} /> : null}
        {info && status && !reach && !cloud ? <ConnectServer hostname={hostname} /> : null}
      </HubSection>
      {run && run.action !== "install" ? <ActionProgress run={run} /> : null}
      {left || (own.data && !status) ? (
        <SettingsSection title="Your own server">
          <Row
            label={left ? `Go on with ${setupName(left)}` : "Set up a server"}
            description={
              left
                ? setupPlace(left)
                : "Keep your Spaces, messages and files on a server you rent. Misty takes you through it."
            }
          >
            <Button variant="secondary" onClick={() => setSettingUp(true)}>
              {left ? "Continue" : "Set up"}
            </Button>
          </Row>
        </SettingsSection>
      ) : null}
    </HubColumn>
  );
}
