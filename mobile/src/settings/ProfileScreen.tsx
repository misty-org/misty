import { ActionSheet, Avatar, Button, ConfirmSheet, Field, GroupRow, PasswordField, Press, RowGroup, Spinner, Text } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { launchImageLibraryAsync } from "expo-image-picker";
import * as Sharing from "expo-sharing";
import { AtSign, CalendarDays, Download, ImageIcon, Mail, Trash2 } from "lucide-react-native";
import { useState } from "react";
import { View } from "react-native";
import { usernameOf, usernameProblem } from "@/account/rules";
import { useAttempt } from "@/account/use_attempt";
import { longDate } from "@/account/words";
import { exported } from "@/model/account_saved";
import { client, useAccount, useMe } from "@/model/account_store";
import type { Pages } from "@/shell/pages";
import { SettingsPage } from "./SettingsPage";

/** iOS won't raise a page while a sheet is still leaving. */
const afterSheet = (act: () => unknown) => void setTimeout(act, 300);

/** What others see of the person, and what the account itself can do: be copied out, or be deleted. */
export function ProfileScreen({ navigation }: NativeStackScreenProps<Pages, "Profile">) {
  const me = useMe();
  const setAccount = useAccount((state) => state.setAccount);
  const [sheet, setSheet] = useState<"picture" | "username" | "export">();
  const { busy, problem, attempt } = useAttempt();
  const close = () => setSheet(undefined);
  const google = me.provider === "google";

  const setPicture = (uri?: string) => attempt(async () => setAccount(await client.setPicture(uri)));
  const pick = async () => {
    const { canceled, assets } = await launchImageLibraryAsync({ mediaTypes: ["images"], allowsEditing: true, quality: 0.9, exif: false });
    const picked = assets?.[0];
    if (!canceled && picked) void setPicture(picked.uri);
  };
  return (
    <SettingsPage title="Profile" onBack={navigation.goBack}>
      <View className="items-center gap-2 pt-3">
        <Press
          accessibilityLabel="Change picture"
          accessibilityState={{ busy }}
          disabled={busy}
          wash="rounded-full bg-control-active"
          onPress={() => (me.picture ? setSheet("picture") : void attempt(pick))}
        >
          <Avatar id={me.id} name={me.username} picture={me.picture} size="xl" />
          {busy ? <View className="absolute inset-0 items-center justify-center rounded-full bg-scrim"><Spinner size="leading" color="cream-bright" /></View> : null}
        </Press>
        <Button size="sm" variant="quiet" label={me.picture ? "Change picture" : "Add a picture"} disabled={busy} onPress={() => (me.picture ? setSheet("picture") : void attempt(pick))} />
        {problem ? <Text size="meta" tone="danger" className="px-6 text-center">{problem}</Text> : null}
      </View>
      <RowGroup>
        <GroupRow label="Username" icon={AtSign} value={me.username} onPress={() => setSheet("username")} />
        <GroupRow label="Email" icon={Mail} value={me.email} />
        <GroupRow label="Member since" icon={CalendarDays} value={longDate(me.createdAt)} />
      </RowGroup>
      <RowGroup note={google ? "Your account signs in with Google, so export or delete it from Misty on your computer." : undefined}>
        <GroupRow label="Export my data" icon={Download} acts disabled={google} onPress={() => setSheet("export")} />
        <GroupRow label="Delete account" icon={Trash2} danger disabled={google} onPress={() => navigation.navigate("DeleteAccount")} />
      </RowGroup>
      <ActionSheet
        open={sheet === "picture"}
        onClose={close}
        label="Picture"
        rows={[
          { label: "Choose a photo", icon: ImageIcon, onPress: () => afterSheet(() => attempt(pick)) },
          { label: "Remove picture", icon: Trash2, danger: true, onPress: () => void setPicture() },
        ]}
      />
      <UsernameSheet open={sheet === "username"} now={me.username} onClose={close} />
      <ExportSheet open={sheet === "export"} onClose={close} />
    </SettingsPage>
  );
}

/** Starts from the name as it is each time it opens. */
function UsernameSheet({ open, now, onClose }: { open: boolean; now: string; onClose: () => void }) {
  const setAccount = useAccount((state) => state.setAccount);
  const [name, setName] = useState(now);
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setName(now);
  }
  const problem = usernameProblem(name);
  return (
    <ConfirmSheet
      open={open}
      onClose={onClose}
      title="Change username"
      confirm="Save"
      disabled={Boolean(problem) || usernameOf(name) === now}
      onConfirm={async () => setAccount(await client.rename(usernameOf(name)))}
    >
      <Field autoFocus label="Username" value={name} onChangeText={setName} error={name && problem ? problem : undefined} autoCapitalize="none" autoCorrect={false} spellCheck={false} maxLength={30} />
    </ConfirmSheet>
  );
}

function ExportSheet({ open, onClose }: { open: boolean; onClose: () => void }) {
  const [password, setPassword] = useState("");
  const close = () => {
    setPassword("");
    onClose();
  };
  return (
    <ConfirmSheet
      open={open}
      onClose={close}
      title="Export your data"
      body="Everything Misty's server holds about your account, in one file. Conversations with agents stay on your computers."
      confirm="Export"
      disabled={!password}
      onConfirm={async () => {
        const data = await client.exportData(password);
        if (exported.exists) exported.delete();
        await exported.write(data);
        afterSheet(() => Sharing.shareAsync(exported.uri));
      }}
    >
      <PasswordField label="Password" value={password} onChangeText={setPassword} />
    </ConfirmSheet>
  );
}
