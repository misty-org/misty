import { BottomSheet, OptionRow, SectionHeading } from "@misty/ui-native";
import { useState } from "react";
import { DevSettings, View } from "react-native";
import * as sample from "@/model/account_sample";
import { save } from "@/model/account_saved";
import { isSample, useAccount } from "@/model/account_store";
import type { Stop } from "@/model/account_types";
import { hasEngine } from "../../modules/session";

const pretending: Record<keyof typeof sample.pretend, string> = {
  slow: "The server is slow",
  fails: "The server can't be reached",
  empty: "Lists are empty",
  ownsSpaces: "They own a Space",
};
const stops: Record<Stop, string> = {
  expired: "The session ended",
  suspended: "The account is suspended",
  update: "Misty is too old",
  unreachable: "The server can't be reached as Misty opens",
};

/**
 * Puts the sample account in each state a page can be in, for looking at them. Development builds
 * open it with a long press on Misty's mark in About and on the welcome page. It is also where they
 * change between the sample account and a real one.
 */
export function SampleSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [, redraw] = useState(0);
  const account = useAccount((state) => state.account);
  const push = useAccount((state) => state.push);
  const flip = (key: keyof typeof sample.pretend) => {
    sample.pretend[key] = !sample.pretend[key];
    if (key === "empty") {
      useAccount.setState({ sessions: undefined, blocked: undefined, computers: undefined });
    }
    redraw((count) => count + 1);
  };
  const then = (act: () => void) => () => {
    onClose();
    setTimeout(act, 300);
  };
  const swap = then(() => {
    save({ sample: !isSample });
    DevSettings.reload();
  });
  const edit = (change: Partial<typeof sample.account>) => account && useAccount.setState({ account: { ...account, ...change } });
  if (!isSample)
    return (
      <BottomSheet open={open} onClose={onClose} title="Development">
        <OptionRow label="Use the sample account" onPress={swap} />
      </BottomSheet>
    );
  return (
    <BottomSheet full open={open} onClose={onClose} title="Sample account">
      {hasEngine ? <OptionRow label="Use a real account" onPress={swap} /> : null}
      <SectionHeading title="Pretend" />
      {(Object.keys(pretending) as (keyof typeof pretending)[]).map((key) => (
        <OptionRow key={key} many label={pretending[key]} selected={sample.pretend[key]} onPress={() => flip(key)} />
      ))}
      {account ? (
        <View>
          <OptionRow many label="They sign in with Google" selected={account.provider === "google"} onPress={() => edit({ provider: account.provider === "google" ? "misty" : "google" })} />
          <OptionRow many label="The account is closing" selected={Boolean(account.deleteAt)} onPress={() => edit({ deleteAt: account.deleteAt ? undefined : Date.now() + 21 * 86_400_000 })} />
          <SectionHeading title="Notifications in iOS" />
          {(["unasked", "granted", "denied"] as const).map((value) => (
            <OptionRow key={value} label={{ unasked: "Not asked yet", granted: "Allowed", denied: "Off" }[value]} selected={push === value} onPress={() => useAccount.setState({ push: value })} />
          ))}
        </View>
      ) : null}
      <SectionHeading title="Go to" />
      {(Object.keys(stops) as Stop[]).map((stop) => (
        <OptionRow key={stop} label={stops[stop]} onPress={then(() => useAccount.setState({ account: account ?? sample.account, stop }))} />
      ))}
      <OptionRow label="Setting up a new account" onPress={then(() => useAccount.setState({ account: sample.account, setup: ["space", "computer", "notifications"], stop: undefined }))} />
    </BottomSheet>
  );
}
