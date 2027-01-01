import {
  afterSheet,
  Button,
  ConfirmSheet,
  Field,
  GroupRow,
  Press,
  RowGroup,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import * as Haptics from "expo-haptics";
import { launchImageLibraryAsync } from "expo-image-picker";
import * as Sharing from "expo-sharing";
import { AtSign, CalendarDays, Download, Hash, ImageIcon, Mail, Trash2 } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Image, View } from "react-native";
import { PictureSheet } from "@/features/account/PictureSheet";
import { ProofSheet } from "@/features/account/Proof";
import { usernameOf, usernameProblem } from "@/features/account/rules";
import { useAttempt } from "@/features/account/useAttempt";
import { longDate } from "@/features/account/words";
import { PersonAvatar } from "@/features/spaces/chats/PersonAvatar";
import { exported } from "@/state/accountSaved";
import { client, useAccount, useMe } from "@/state/accountStore";
import type { Pages } from "@/app/shell/pages";
import { onAndroid } from "@/app/shell/thisPhone";
import { SettingsPage } from "./SettingsPage";

/** What others see of the person, and what the account itself can do: be copied out, or be deleted. */
export function ProfileScreen({ route, navigation }: NativeStackScreenProps<Pages, "Profile">) {
  const me = useMe();
  const setAccount = useAccount((state) => state.setAccount);
  const [sheet, setSheet] = useState<"picture" | "username" | "export" | undefined>(
    route.params?.exporting ? "export" : undefined,
  );
  const [asked, setAsked] = useState(route.params);
  if (route.params !== asked) {
    setAsked(route.params);
    if (route.params?.exporting) setSheet("export");
  }
  const { busy, problem, attempt } = useAttempt();
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    if (!copied) return;
    const timer = setTimeout(() => setCopied(false), 2000);
    return () => clearTimeout(timer);
  }, [copied]);
  const close = () => setSheet(undefined);
  const face = (
    <PersonAvatar
      id={me.id}
      name={me.username}
      picture={me.picture}
      outline={me.outline}
      size="xl"
    />
  );
  const pickBanner = async () => {
    // iOS only cuts squares, so there the middle of the whole photo is used.
    const { canceled, assets } = await launchImageLibraryAsync({
      mediaTypes: ["images"],
      allowsEditing: onAndroid,
      aspect: [3, 1],
      quality: 0.9,
      exif: false,
    });
    if (!canceled && assets?.[0]) setAccount(await client.setBanner(assets[0].uri));
  };
  return (
    <SettingsPage title="Profile" onBack={navigation.goBack}>
      <View>
        <Press
          accessibilityLabel={me.banner ? "Change banner" : "Add a banner"}
          accessibilityState={{ busy }}
          disabled={busy}
          wash="rounded-xl bg-control-active"
          className="mx-3 items-center justify-center overflow-hidden rounded-xl bg-row-hover"
          style={{ aspectRatio: 3 }}
          onPress={() => void attempt(pickBanner)}
        >
          {me.banner ? (
            <Image source={{ uri: me.banner }} className="size-full" />
          ) : (
            <Text size="meta" tone="muted">
              Add a banner
            </Text>
          )}
          {busy ? (
            <View className="absolute inset-0 items-center justify-center bg-scrim">
              <Spinner size="leading" color="cream-bright" />
            </View>
          ) : null}
        </Press>
        <View className="-mt-10 items-center gap-2">
          <Press
            accessibilityLabel="Edit picture"
            wash="rounded-full bg-control-active"
            className="rounded-full border-[3px] border-charcoal-bg"
            onPress={() => setSheet("picture")}
          >
            {face}
          </Press>
          <View className="flex-row flex-wrap justify-center gap-2">
            <Button
              size="sm"
              variant="quiet"
              label="Edit picture"
              icon={ImageIcon}
              onPress={() => setSheet("picture")}
            />
            {me.banner ? (
              <Button
                size="sm"
                variant="quiet"
                label="Remove banner"
                icon={Trash2}
                disabled={busy}
                onPress={() => void attempt(async () => setAccount(await client.setBanner()))}
              />
            ) : null}
          </View>
        </View>
        {problem ? (
          <Text
            accessibilityRole="alert"
            size="meta"
            tone="danger"
            className="px-6 pt-2 text-center"
          >
            {problem}
          </Text>
        ) : null}
      </View>
      <RowGroup>
        <GroupRow
          label="Username"
          icon={AtSign}
          value={me.username}
          onPress={() => setSheet("username")}
        />
        <GroupRow label="Email" icon={Mail} value={me.email} />
        <GroupRow label="Member since" icon={CalendarDays} value={longDate(me.createdAt)} />
        <GroupRow
          acts
          label="User ID"
          line={me.id}
          icon={Hash}
          value={copied ? "Copied" : "Copy"}
          onPress={() => {
            void Clipboard.setStringAsync(me.id);
            void Haptics.selectionAsync();
            setCopied(true);
          }}
        />
      </RowGroup>
      <RowGroup>
        <GroupRow
          label="Export my data"
          line="Download a copy of your account information"
          icon={Download}
          acts
          onPress={() => setSheet("export")}
        />
        <GroupRow
          label="Delete account"
          line="Removed after 30 days"
          icon={Trash2}
          danger
          onPress={() => navigation.navigate("DeleteAccount")}
        />
      </RowGroup>
      <PictureSheet
        drawn
        open={sheet === "picture"}
        onClose={close}
        title="Edit picture"
        face={face}
        outline={me.outline}
        onPicture={async (uri) => setAccount(await client.setPicture(uri))}
        onOutline={async (color) => setAccount(await client.setOutline(color))}
        onRemove={me.picture ? async () => setAccount(await client.setPicture()) : undefined}
      />
      <UsernameSheet open={sheet === "username"} now={me.username} onClose={close} />
      <ProofSheet
        open={sheet === "export"}
        onClose={close}
        title="Export your data"
        body="Everything Misty's server holds about your account, your own conversations with agents included, in one file. Build chats others shared with you aren't included, except what you wrote in them, unless you copied them. Links to your files in it work for 15 minutes."
        confirm="Export"
        onProven={async (proof) => {
          const data = await client.exportData(proof);
          if (exported.exists) exported.delete();
          await exported.write(data);
          // The sheet leaves once this is done.
          setTimeout(() => afterSheet(() => Sharing.shareAsync(exported.uri)), 100);
        }}
      />
    </SettingsPage>
  );
}

/** Starts from the name as it is each time it opens. */
function UsernameSheet({
  open,
  now,
  onClose,
}: {
  open: boolean;
  now: string;
  onClose: () => void;
}) {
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
      <Field
        autoFocus
        label="Username"
        value={name}
        onChangeText={setName}
        error={name && problem ? problem : undefined}
        autoCapitalize="none"
        autoCorrect={false}
        spellCheck={false}
        maxLength={30}
      />
    </ConfirmSheet>
  );
}
