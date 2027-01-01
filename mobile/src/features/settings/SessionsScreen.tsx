import {
  ActionSheet,
  Button,
  ConfirmSheet,
  GroupRow,
  Notice,
  PaneLoading,
  RowGroup,
  SectionHeading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Globe,
  LogOut,
  Monitor,
  MonitorSmartphone,
  Smartphone,
  SquareTerminal,
} from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { useLoad } from "@/features/account/useAttempt";
import { activeText, sessionName, sessionPlace } from "@/features/account/words";
import { client, useAccount } from "@/state/accountStore";
import type { Session } from "@/state/accountTypes";
import type { Pages } from "@/app/shell/pages";
import { phoneWord } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

const iconOf = ({ platform, commandLine }: Session) =>
  commandLine
    ? SquareTerminal
    : platform === "ios" || platform === "android"
      ? Smartphone
      : platform === "web"
        ? Globe
        : Monitor;

/** Everywhere the account is signed in, with a way to end each. */
export function SessionsScreen({ navigation }: NativeStackScreenProps<Pages, "Sessions">) {
  const { sessions, loadSessions } = useAccount();
  const { problem, retry } = useLoad(loadSessions);
  // Keeps the session drawn while its sheet slides away.
  const [ending, setEnding] = useState<Session>();
  const [asking, setAsking] = useState<"one" | "others">();
  const [filtering, setFiltering] = useState(false);
  const [device, setDevice] = useState<string>();
  const [said, setSaid] = useState<string>();
  const close = () => setAsking(undefined);
  const here = sessions?.find((item) => item.current);
  // One device can hold several sessions, such as the app and a terminal. This phone's own name comes first.
  const devices = new Map<string, string>();
  for (const item of sessions ?? [])
    if (item.deviceId && (!devices.has(item.deviceId) || item.current))
      devices.set(item.deviceId, `${sessionName(item)}${item.current ? " (this device)" : ""}`);
  const fits = (item: Session) => !device || item.deviceId === device;
  const everyOther = sessions?.filter((item) => !item.current) ?? [];
  const others =
    sessions
      ?.filter((item) => !item.current && fits(item))
      .sort((a, b) => b.lastUsedAt - a.lastUsedAt) ?? [];
  const drop = (gone: (item: Session) => boolean) =>
    useAccount.setState((state) => ({ sessions: state.sessions?.filter((item) => !gone(item)) }));
  return (
    <SettingsPage title="Where you're signed in" onBack={navigation.goBack}>
      {!sessions ? (
        <PaneLoading label="Loading where you're signed in" problem={problem} onRetry={retry} />
      ) : (
        <>
          {said ? <Notice className="mx-3" message={said} /> : null}
          {problem ? (
            <Notice
              tone="error"
              className="mx-3"
              message={problem}
              action={{ label: "Try again", onPress: retry }}
            />
          ) : null}
          {devices.size > 1 || device ? (
            <RowGroup>
              <GroupRow
                acts
                label="Device"
                icon={MonitorSmartphone}
                value={device ? (devices.get(device) ?? "Unavailable device") : "All devices"}
                onPress={() => setFiltering(true)}
              />
            </RowGroup>
          ) : null}
          {here && fits(here) ? (
            <RowGroup>
              <GroupRow
                label={sessionName(here)}
                line={[`This ${phoneWord}`, sessionPlace(here)].filter(Boolean).join(" · ")}
                icon={iconOf(here)}
              />
            </RowGroup>
          ) : null}
          {others.length ? (
            <>
              <View className="gap-1">
                <SectionHeading title="Other devices" />
                <RowGroup>
                  {others.map((item) => (
                    <GroupRow
                      key={item.id}
                      label={sessionName(item)}
                      line={[sessionPlace(item), activeText(item.lastUsedAt)]
                        .filter(Boolean)
                        .join(" · ")}
                      icon={iconOf(item)}
                      end={
                        <Button
                          label="Sign out"
                          accessibilityHint={sessionName(item)}
                          onPress={() => {
                            setEnding(item);
                            setAsking("one");
                          }}
                        />
                      }
                    />
                  ))}
                </RowGroup>
              </View>
            </>
          ) : device && !(here && fits(here)) ? (
            <Text tone="muted" className="px-6 text-center">
              No active sessions on that device
            </Text>
          ) : null}
          {!device && everyOther.length ? (
            <RowGroup>
              <GroupRow
                label="Sign out everywhere else"
                icon={LogOut}
                danger
                acts
                onPress={() => setAsking("others")}
              />
            </RowGroup>
          ) : null}
        </>
      )}
      <ActionSheet
        open={filtering}
        onClose={() => setFiltering(false)}
        label="Filter sessions by device"
        rows={[
          { label: "All devices", selected: !device, onPress: () => setDevice(undefined) },
          ...[...devices].map(([value, label]) => ({
            label,
            selected: device === value,
            onPress: () => setDevice(value),
          })),
        ]}
      />
      <ConfirmSheet
        danger
        open={asking === "one"}
        onClose={close}
        title={`Sign out of ${ending ? sessionName(ending) : "this device"}?`}
        body="It has to sign in again to reach your account."
        confirm="Sign out"
        onConfirm={async () => {
          if (!ending) return;
          await client.endSession(ending.id);
          drop((item) => item.id === ending.id);
          setSaid(`${sessionName(ending)} was signed out.`);
        }}
      />
      <ConfirmSheet
        danger
        open={asking === "others"}
        onClose={close}
        title={
          everyOther.length === 1
            ? "Sign out of 1 other session?"
            : `Sign out of ${everyOther.length} other sessions?`
        }
        body="Every other device has to sign in again to reach your account."
        confirm="Sign out"
        onConfirm={async () => {
          const count = everyOther.length;
          await client.endOtherSessions();
          setSaid(
            count === 1
              ? "1 other session was signed out."
              : `${count} other sessions were signed out.`,
          );
          drop((item) => !item.current);
        }}
      />
    </SettingsPage>
  );
}
