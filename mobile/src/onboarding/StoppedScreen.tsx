import { Button, Icon, SectionHeading, StepPage, Text } from "@misty/ui-native";
import { CloudOff, Download, ShieldAlert, type LucideIcon } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { openLink } from "@/account/links";
import { OtherAccounts } from "@/account/OtherAccounts";
import { useAttempt } from "@/account/use_attempt";
import { client, useAccount } from "@/model/account_store";
import { mistyCloud, serverName } from "@/model/servers";
import type { Stop } from "@/model/account_types";
import { openAccount } from "@/model/switch_account";

const pages: Record<Exclude<Stop, "expired">, { icon: LucideIcon; title: string; line: string }> = {
  suspended: { icon: ShieldAlert, title: "Your account is suspended", line: "You can't use Misty with it for now. Write to support if you think this is a mistake." },
  update: { icon: Download, title: "Update Misty", line: "This version is too old to work with your server. Your account and work are safe." },
  unreachable: { icon: CloudOff, title: "Misty can't be reached", line: "Check your connection. Agents already working on your computers keep going." },
};

/** Covers the app while nothing in it can be used, with the way out. */
export function StoppedScreen() {
  const { stop, server, check, forget, others } = useAccount();
  const [opening, setOpening] = useState<string>();
  const { problem: unopened, attempt: tryOpen } = useAttempt();
  const { busy, problem, attempt } = useAttempt();
  if (!stop || stop === "expired") return null;
  const page = pages[stop];
  const own = server !== mistyCloud;
  const line = !own
    ? page.line
    : stop === "unreachable"
      ? `${serverName(server)} doesn't answer. Check your connection, or whether the server is running.`
      : stop === "suspended"
        ? "You can't use Misty with it for now. Contact whoever runs your Misty server."
        : page.line;
  return (
    <StepPage
      icon={<Icon icon={page.icon} size={36} color="cream-bright" />}
      title={page.title}
      line={line}
      actions={
        <>
          {stop === "suspended" ? own ? null : (
            <Button size="lg" variant="primary" label="Contact support" onPress={() => void openLink("support")} />
          ) : stop === "update" ? (
            <Button size="lg" variant="primary" label="Get the update" onPress={() => void openLink("download")} />
          ) : (
            <Button size="lg" variant="primary" label="Try again" busy={busy} onPress={() => void attempt(check)} />
          )}
          <Button
            size="lg"
            variant="quiet"
            label="Sign out"
            disabled={busy}
            onPress={() => {
              void client.signOut();
              forget();
            }}
          />
        </>
      }
    >
      {problem ? <Text size="meta" tone="danger" className="px-1">Still no answer. Try again in a moment.</Text> : null}
      {others.length && stop !== "update" ? (
        <View className="-mx-3">
          <SectionHeading title="Switch accounts" />
          {unopened ? <Text size="meta" tone="danger" className="px-4 pb-2">{unopened}</Text> : null}
          <OtherAccounts
            accounts={others}
            opening={opening}
            onPress={({ account }) => {
              setOpening(account.id);
              void tryOpen(() => openAccount(account.id)).then((worked) => !worked && setOpening(undefined));
            }}
          />
        </View>
      ) : null}
    </StepPage>
  );
}
