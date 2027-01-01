import { healthNames, readServerStatus, type ServerStatus } from "@misty/core/account/serverInfo";
import {
  GroupRow,
  IconButton,
  PaneLoading,
  RowGroup,
  SectionHeading,
  StateMark,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { RefreshCw } from "lucide-react-native";
import { View } from "react-native";
import { useAccount } from "@/state/accountStore";
import { useLoaded } from "@/state/loaded";
import { ownerServer } from "@/state/ownerServer";
import { ServerError } from "@/state/server";
import { mistyCloud, serverName } from "@/state/servers";
import { SettingsPage } from "@/features/settings/SettingsPage";
import type { Pages } from "@/app/shell/pages";

const timeText = (at: string) =>
  Number.isNaN(Date.parse(at))
    ? ""
    : new Date(at).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" });

/** Only the server's owner may read its health; a 403 or 404 means somebody else runs it. */
async function readOwnStatus(): Promise<{ status: ServerStatus | null }> {
  try {
    return { status: await readServerStatus(ownerServer) };
  } catch (reason) {
    if (reason instanceof ServerError && (reason.status === 403 || reason.status === 404)) {
      return { status: null };
    }
    throw reason;
  }
}

/** The server this phone connects to, plus health, backups and updates for whoever runs it. */
export function ServerStatusScreen({ navigation }: NativeStackScreenProps<Pages, "ServerStatus">) {
  const account = useAccount((state) => state.account);
  const server = useAccount((state) => state.server);
  const runsServer = Boolean(account?.runsServer);
  const cloud = server === mistyCloud;
  const loadKey = runsServer && account?.id ? `${server} ${account.id}` : "";
  const { answer, problem, loading, reload } = useLoaded(loadKey, readOwnStatus);
  const status = answer?.status ?? null;
  const mark = (ok: boolean) => ({
    end: <StateMark state={ok ? "done" : "failed"} />,
    spoken: ok ? "Working" : "Needs a look",
  });

  return (
    <SettingsPage
      title="Server"
      onBack={navigation.goBack}
      actions={
        runsServer ? (
          <IconButton label="Check again" icon={RefreshCw} disabled={loading} onPress={reload} />
        ) : undefined
      }
    >
      <View className="gap-1">
        <SectionHeading title="This server" />
        <RowGroup
          note={runsServer ? undefined : "To set up your own server, open Hub on a computer."}
        >
          <GroupRow label="Server" value={serverName(server)} />
          {!runsServer || (answer && !status) ? (
            <GroupRow
              label="Updates and backups"
              line={cloud ? "Misty looks after them." : "The server’s owner looks after them."}
            />
          ) : null}
        </RowGroup>
      </View>
      {!runsServer ? null : !answer || problem ? (
        <PaneLoading
          label="Checking the server"
          problem={problem && `The server didn’t say how it is. ${problem}`}
          onRetry={reload}
        />
      ) : status ? (
        <>
          <View className="gap-1">
            <SectionHeading title="Health" />
            <RowGroup>
              {status.health.map(({ id, ok, detail }) => (
                <GroupRow
                  key={id}
                  label={healthNames[id] ?? id}
                  line={detail || undefined}
                  lines={3}
                  {...mark(ok)}
                />
              ))}
            </RowGroup>
          </View>
          <View className="gap-1">
            <SectionHeading title="Backups and updates" />
            <RowGroup note="Update it, back it up and change it in Hub on a computer.">
              <GroupRow
                label="Last backup"
                line={[
                  timeText(status.backups.last_at) || "None yet",
                  status.backups.ok ? "" : status.backups.detail,
                ]
                  .filter(Boolean)
                  .join(". ")}
                lines={3}
                {...mark(status.backups.ok)}
              />
              <GroupRow
                label="Version"
                line={status.update.available ? `${status.update.latest} is ready` : undefined}
                value={status.version}
              />
              {timeText(status.started_at) ? (
                <GroupRow label="Running since" value={timeText(status.started_at)} />
              ) : null}
            </RowGroup>
          </View>
        </>
      ) : null}
    </SettingsPage>
  );
}
