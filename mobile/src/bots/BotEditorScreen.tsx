import type { BotPermissionMode, BotSiteConfig } from "@misty/work/bots/bot_card_types";
import { cardFolders, cardTeams, isBypassRisky, parseCsvList, parseSiteOrigins } from "@misty/work/bots/bot_card_words";
import { BOT_PROVIDERS, providerName } from "@misty/work/bots/provider_status";
import { listReachableDevices } from "@misty/work/devices/device_picker";
import {
  ActionSheet,
  BOT_SPRITES,
  BotIcon,
  BottomSheet,
  Button,
  ButtonPair,
  ChoiceGroup,
  ChoiceTile,
  ConfirmSheet,
  EmptyState,
  Field,
  FormBody,
  GroupRow,
  Mark,
  Notice,
  OptionRow,
  PageHeader,
  PhoneBotCard,
  RowGroup,
  SectionHeading,
  SwitchRow,
  Text,
} from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { Bot, Globe, ListTodo, Monitor, Shield, Trash2, Users } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { useDoing } from "@/model/asked";
import {
  emptyBotCardSpec,
  newSignedBotDraft,
  useBots,
  type SaveSignedBotDraft,
} from "@/model/bot_store";
import { useChats } from "@/model/chat_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import { useTasks } from "@/model/task_store";
import type { Pages } from "@/shell/pages";
import { phoneWord } from "@/shell/this_phone";
import { bypassWarning, cardDisplay } from "./card_display";

const siteText = (site: BotSiteConfig) => site.origin.replace(/^https:\/\//i, "");

function summarizeConversationDraft(brief: string): {
  suggestedName: string;
  job: string;
  instructions: string;
  openWeb: boolean;
  sites: BotSiteConfig[];
} {
  const cleaned = brief.trim();
  const urls = cleaned.match(/https?:\/\/[^\s,)]+/gi) ?? [];
  const sites = parseSiteOrigins(urls.join(","));
  const openWeb = /\b(web|search|browse|website|internet|online)\b/i.test(cleaned) && sites.length === 0;
  const words = cleaned
    .replace(/https?:\/\/\S+/g, "")
    .replace(/[^a-zA-Z0-9\s]/g, " ")
    .trim()
    .split(/\s+/)
    .filter(Boolean);
  const suggestedName =
    words.length > 0
      ? words
          .slice(0, 3)
          .map((w) => w[0]!.toUpperCase() + w.slice(1).toLowerCase())
          .join(" ")
      : "New Bot";
  return {
    suggestedName,
    job: cleaned.slice(0, 140),
    instructions: cleaned,
    openWeb,
    sites,
  };
}

/**
 * Conversational Bot creator & signed card editor.
 * New Bots start by describing the job in plain language, previewing the signed `<PhoneBotCard>`,
 * and confirming with Face ID / passcode. Existing Bots require re-signing whenever powers rise.
 */
export function BotEditorScreen({ route, navigation }: NativeStackScreenProps<Pages, "BotEditor">) {
  const existing = useBots((state) => state.bots.find((item) => item.id === route.params?.id));
  const spaces = useChats((state) => state.spaces);
  const teams = useTasks((state) => state.teams);
  const trustedDevices = useDeviceTrust((state) => state.devices);

  const [step, setStep] = useState<"describe" | "edit" | "confirm">(existing ? "edit" : "describe");
  const [brief, setBrief] = useState("");
  const [draft, setDraft] = useState<SaveSignedBotDraft>(() => {
    if (existing) {
      return {
        id: existing.id,
        thread_id: existing.thread_id,
        name: existing.name,
        avatar: existing.avatar || BOT_SPRITES[0]?.id || "",
        provider: existing.provider,
        model: existing.model,
        instructions: existing.instructions,
        default_device_id: existing.default_device_id,
        usual_space_id: existing.usual_space_id,
        permission_mode: existing.permission_mode,
        daily_minutes_limit: existing.daily_minutes_limit,
        daily_usd_limit_cents: existing.daily_usd_limit_cents,
        card: existing.card ?? emptyBotCardSpec({
          job: existing.instructions,
          provider: existing.provider,
          model: existing.model,
          usual_space_id: existing.usual_space_id,
          permission_mode: existing.permission_mode,
          daily_minutes_limit: existing.daily_minutes_limit,
          daily_usd_limit_cents: existing.daily_usd_limit_cents,
          default_device_id: existing.default_device_id,
        }),
        expected_revision: existing.revision,
        current_card_version: existing.card_version,
      };
    }
    return {
      ...newSignedBotDraft(),
      avatar: BOT_SPRITES[0]?.id ?? "",
      usual_space_id: spaces[0]?.id ?? null,
    };
  });

  const [sitesText, setSitesText] = useState(() =>
    draft.card.sites.map(siteText).join(", "),
  );
  const [dailyMinutesText, setDailyMinutesText] = useState(String(draft.daily_minutes_limit || 60));
  const [dailyUsdText, setDailyUsdText] = useState(
    draft.daily_usd_limit_cents > 0 ? String(draft.daily_usd_limit_cents / 100) : "",
  );
  const [foldersText, setFoldersText] = useState(() => cardFolders(draft.card.allowed_projects).join(", "));
  const [teamIds, setTeamIds] = useState(() => cardTeams(draft.card.allowed_projects));
  const [sheet, setSheet] = useState<"device" | "space" | "teams" | "agent" | "delete">();
  const { doing, problem, setProblem, run } = useDoing();

  const reachableDevices = useMemo(
    () =>
      listReachableDevices(trustedDevices, {
        provider: draft.provider,
        needsBrowser: draft.card.open_web_enabled || parseSiteOrigins(sitesText).length > 0,
      }),
    [draft.card.open_web_enabled, draft.provider, sitesText, trustedDevices],
  );

  const selectedDeviceName =
    trustedDevices.find((d) => d.device_id === draft.default_device_id)?.name ??
    (draft.default_device_id || "Choose per run");
  const selectedSpaceName =
    spaces.find((s) => s.id === draft.usual_space_id)?.name ?? "None";

  const spaceTeams = teams.filter((team) => team.space_id === draft.usual_space_id && !team.archived_at);
  // One that is on the card but not in the Space any more stays there to be taken off.
  const teamChoices = [
    ...spaceTeams.map(({ id, name }) => ({ id, name })),
    ...teamIds.filter((id) => !spaceTeams.some((team) => team.id === id)).map((id) => ({ id, name: id })),
  ];
  const pickSpace = (usual_space_id: string | null) => {
    if (usual_space_id !== draft.usual_space_id) setTeamIds([]);
    setDraft((now) => ({ ...now, usual_space_id }));
  };

  const assembledDraft = useMemo<SaveSignedBotDraft>(() => {
    // A site that was there already keeps whether the Bot may click on it.
    const known = new Map(draft.card.sites.map((site) => [site.origin.toLowerCase(), site]));
    const sites = parseSiteOrigins(sitesText).map((site) => known.get(site.origin) ?? site);
    const minutes = Math.max(5, Math.min(1440, Number.parseInt(dailyMinutesText, 10) || 60));
    const usdCents = Math.max(0, Math.round((Number.parseFloat(dailyUsdText.replace(",", ".")) || 0) * 100));
    const card = emptyBotCardSpec({
      ...draft.card,
      job: (draft.card.job || draft.instructions || draft.name).trim(),
      provider: draft.provider,
      model: draft.model.trim(),
      usual_space_id: draft.usual_space_id,
      allowed_spaces: draft.usual_space_id ? [draft.usual_space_id] : [],
      sites,
      allowed_projects: [...cardFolders(parseCsvList(foldersText)), ...teamIds],
      permission_mode: draft.permission_mode,
      daily_minutes_limit: minutes,
      daily_usd_limit_cents: usdCents,
      default_device_id: draft.default_device_id,
    });
    return {
      ...draft,
      daily_minutes_limit: minutes,
      daily_usd_limit_cents: usdCents,
      card,
    };
  }, [dailyMinutesText, dailyUsdText, draft, foldersText, sitesText, teamIds]);
  const risky = isBypassRisky(assembledDraft.card);

  const applyBrief = () => {
    const parsed = summarizeConversationDraft(brief);
    setDraft((now) => ({
      ...now,
      name: now.name.trim() || parsed.suggestedName,
      instructions: parsed.instructions,
      card: {
        ...now.card,
        job: parsed.job,
        open_web_enabled: parsed.openWeb,
        sites: parsed.sites,
      },
    }));
    if (parsed.sites.length > 0) {
      setSitesText(parsed.sites.map(siteText).join(", "));
    }
    setStep("confirm");
  };

  /** Goes on with the fields. What was already written about the job stays. */
  const configure = () => {
    const { job, instructions } = summarizeConversationDraft(brief);
    if (job) setDraft((now) => ({ ...now, instructions, card: { ...now.card, job } }));
    setStep("edit");
  };

  const handleConfirmAndSign = () =>
    void run("sign", async () => {
      const typed = parseCsvList(foldersText);
      if (cardFolders(typed).length < typed.length) throw new Error("Type a folder's whole path, such as /Users/you/code/shop.");
      const saved = await useBots.getState().saveSignedCard(assembledDraft);
      if (existing) navigation.goBack();
      else navigation.replace("Conversation", { id: saved.thread_id });
    });

  if (!existing && !spaces.length)
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="New Bot" onBack={navigation.goBack} />
        <EmptyState title="Join a Space first" line="Bots belong to your account and work with your Spaces. Create or join at least one Space before creating a Bot." />
      </View>
    );

  if (step === "describe") {
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="New Bot" onBack={navigation.goBack} />
        <FormBody
          contentStyle={{ paddingTop: 16, paddingBottom: 18, gap: 16 }}
          footClassName="px-3"
          foot={
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Configure manually" onPress={configure} />
              <Button
                size="lg"
                variant="primary"
                label="Review Bot card"
                disabled={!brief.trim()}
                onPress={applyBrief}
              />
            </ButtonPair>
          }
        >
          <View className="gap-3 px-3">
            <Text size="page" weight="semibold" tone="bright">
              What should this Bot look after?
            </Text>
            <Text size="meta" tone="muted">
              Describe the job in plain language. Misty will draft its Bot card for you to review and sign with Face ID or your passcode.
            </Text>
            <Field
              multiline
              autoFocus
              label="Bot job"
              placeholder="e.g. Check my course assignments every morning, plan study blocks on my calendar, and keep notes in Engineering."
              value={brief}
              onChangeText={setBrief}
              className="min-h-40"
            />
          </View>
        </FormBody>
      </View>
    );
  }

  if (step === "confirm") {
    const nextVersion = Math.max(1, (assembledDraft.current_card_version ?? 0) + 1);
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader
          title={existing ? "Confirm updated card" : "Confirm new Bot"}
          onBack={() => setStep("edit")}
        />
        <FormBody contentStyle={{ padding: 14, gap: 14 }}>
          {problem ? (
            <Notice
              tone="error"
              message={problem}
              action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
            />
          ) : null}
          {risky ? <Notice message={bypassWarning} /> : null}
          <PhoneBotCard
            name={assembledDraft.name.trim() || "New Bot"}
            botSeed={assembledDraft.id}
            botVariant={assembledDraft.avatar || undefined}
            {...cardDisplay(assembledDraft.card, teams)}
            defaultDevice={selectedDeviceName}
            usualSpace={selectedSpaceName}
            automationsSummary={
              assembledDraft.card.automations_summary.length > 0
                ? assembledDraft.card.automations_summary.join(", ")
                : "None yet"
            }
            signature={{
              version: nextVersion,
              signerDevice: `This ${phoneWord}`,
              status: existing ? "needs_resign" : "unsigned",
            }}
            confirmLabel={existing ? "Sign & save" : "Sign & create"}
            busy={doing === "sign"}
            onCancel={navigation.goBack}
            onEdit={() => setStep("edit")}
            onConfirm={handleConfirmAndSign}
          />
        </FormBody>
      </View>
    );
  }

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={existing ? "Edit Bot" : "Configure Bot"} onBack={navigation.goBack} />
      <FormBody
        contentStyle={{ paddingBottom: 18, gap: 16 }}
        footClassName="px-3"
        foot={
          <>
            {problem ? <Notice tone="error" message={problem} /> : null}
            <ButtonPair>
              <Button size="lg" variant="quiet" label="Cancel" disabled={Boolean(doing)} onPress={navigation.goBack} />
              <Button
                size="lg"
                variant="primary"
                label="Review & sign"
                disabled={!assembledDraft.name.trim() || Boolean(doing)}
                onPress={() => setStep("confirm")}
              />
            </ButtonPair>
          </>
        }
      >
        <View className="gap-1.5 pt-3">
          <View className="items-center pb-2">
            <BotIcon variant={draft.avatar || undefined} seed={draft.id} size={72} state="working" />
          </View>
          <View accessibilityRole="radiogroup" accessibilityLabel="Look" className="flex-row flex-wrap justify-center px-2">
            {BOT_SPRITES.map(({ id }) => (
              <ChoiceTile
                key={id}
                label={id.replaceAll("-", " ")}
                selected={id === draft.avatar}
                onPress={() => setDraft((now) => ({ ...now, avatar: id }))}
              >
                <BotIcon variant={id} seed={id} size={30} />
              </ChoiceTile>
            ))}
          </View>
        </View>

        <View className="gap-3 px-3">
          <Field
            label="Name"
            value={draft.name}
            maxLength={80}
            onChangeText={(name) => setDraft((now) => ({ ...now, name }))}
          />
          <Field
            label="Job summary"
            value={draft.card.job}
            onChangeText={(job) => setDraft((now) => ({ ...now, card: { ...now.card, job } }))}
          />
          <View className="gap-1.5">
            <Text size="meta" tone="muted" className="px-1">Permission mode</Text>
            <ChoiceGroup
              label="Permission mode"
              value={draft.permission_mode}
              onChange={(permission_mode: BotPermissionMode) =>
                setDraft((now) => ({ ...now, permission_mode }))
              }
              options={[
                { value: "ask", label: "Ask" },
                { value: "approved_ahead", label: "Approved ahead" },
                { value: "bypass", label: "Bypass" },
              ]}
            />
          </View>
          {risky ? <Notice message={bypassWarning} /> : null}
        </View>

        <RowGroup note="Default computer is optional. When omitted, you pick a reachable computer per run.">
          <GroupRow
            icon={Monitor}
            label="Default computer"
            value={selectedDeviceName}
            onPress={() => setSheet("device")}
          />
          <GroupRow
            icon={Users}
            label="Usual Space"
            value={selectedSpaceName}
            onPress={() => setSheet("space")}
          />
          {teamChoices.length ? (
            <GroupRow
              icon={ListTodo}
              label="Teams"
              value={teamIds.length ? teamChoices.flatMap((team) => (teamIds.includes(team.id) ? team.name : [])).join(", ") : "Every team"}
              onPress={() => setSheet("teams")}
            />
          ) : null}
          <GroupRow
            icon={Bot}
            label="Agent"
            value={providerName(draft.provider)}
            onPress={() => setSheet("agent")}
          />
        </RowGroup>

        <RowGroup>
          <SwitchRow
            icon={Globe}
            label="Open web access"
            line="Allows browsing public websites on a Mac"
            on={draft.card.open_web_enabled}
            onChange={(open_web_enabled) =>
              setDraft((now) => ({ ...now, card: { ...now.card, open_web_enabled } }))
            }
          />
          <SwitchRow
            icon={Shield}
            label="Command line"
            line="Allows running locked shell commands on eligible computers"
            on={draft.card.command_line_enabled}
            onChange={(command_line_enabled) =>
              setDraft((now) => ({ ...now, card: { ...now.card, command_line_enabled } }))
            }
          />
        </RowGroup>

        <View className="gap-3 px-3">
          <Field
            label="My sites (comma-separated)"
            placeholder="canvas.university.edu, github.com"
            autoCapitalize="none"
            autoCorrect={false}
            value={sitesText}
            onChangeText={setSitesText}
          />
          <Field
            label="Folders it may code in (comma-separated)"
            placeholder="/Users/you/code/shop"
            autoCapitalize="none"
            autoCorrect={false}
            value={foldersText}
            onChangeText={setFoldersText}
          />
          <Field
            multiline
            label="Instructions"
            value={draft.instructions}
            onChangeText={(instructions) => setDraft((now) => ({ ...now, instructions }))}
            className="min-h-28"
          />
          <Field
            label="Model (optional)"
            autoCapitalize="none"
            autoCorrect={false}
            value={draft.model}
            onChangeText={(model) => setDraft((now) => ({ ...now, model }))}
          />
          <View className="flex-row gap-3">
            <View className="flex-1">
              <Field
                label="Daily minutes"
                keyboardType="number-pad"
                value={dailyMinutesText}
                onChangeText={setDailyMinutesText}
              />
            </View>
            <View className="flex-1">
              <Field
                label="Daily USD cap"
                placeholder="No cap"
                keyboardType="decimal-pad"
                value={dailyUsdText}
                onChangeText={setDailyUsdText}
              />
            </View>
          </View>
        </View>

        {existing ? (
          <RowGroup>
            <GroupRow
              icon={Trash2}
              label="Delete Bot"
              danger
              acts
              onPress={() => setSheet("delete")}
            />
          </RowGroup>
        ) : null}
      </FormBody>

      <BottomSheet
        open={sheet === "device"}
        onClose={() => setSheet(undefined)}
        title="Default computer"
      >
        <View className="pb-3">
          <OptionRow
            label="Choose per run (no default)"
            selected={draft.default_device_id === null}
            onPress={() => {
              setDraft((now) => ({ ...now, default_device_id: null }));
              setSheet(undefined);
            }}
          />
          {reachableDevices.length === 0 ? (
            <Text size="meta" tone="muted" className="px-4 py-2">
              No reachable computers are online right now.
            </Text>
          ) : (
            reachableDevices.map(({ device, eligible, unmetReasons }) => (
              <OptionRow
                key={device.device_id}
                label={device.name || device.device_id}
                detail={eligible ? "Reachable" : unmetReasons.join(" · ")}
                disabled={!eligible}
                selected={draft.default_device_id === device.device_id}
                onPress={() => {
                  setDraft((now) => ({ ...now, default_device_id: device.device_id }));
                  setSheet(undefined);
                }}
              />
            ))
          )}
        </View>
      </BottomSheet>

      <ActionSheet
        open={sheet === "space"}
        onClose={() => setSheet(undefined)}
        label="Usual Space"
        rows={[
          {
            label: "None",
            selected: draft.usual_space_id === null,
            onPress: () => pickSpace(null),
          },
          ...spaces.map((space) => ({
            label: space.name,
            selected: draft.usual_space_id === space.id,
            onPress: () => pickSpace(space.id),
          })),
        ]}
      />

      <BottomSheet open={sheet === "teams"} onClose={() => setSheet(undefined)} title="Teams">
        <Text size="meta" tone="muted" className="px-4 pb-2">
          Pick none to let it work with every team of its Space.
        </Text>
        <View className="pb-3">
          {teamChoices.map(({ id, name: label }) => (
            <OptionRow
              key={id}
              label={label}
              selected={teamIds.includes(id)}
              onPress={() => setTeamIds((now) => (now.includes(id) ? now.filter((other) => other !== id) : [...now, id]))}
            />
          ))}
        </View>
      </BottomSheet>

      <BottomSheet open={sheet === "agent"} onClose={() => setSheet(undefined)} title="Agent">
        <SectionHeading title="Provider" />
        <View className="pb-3">
          {BOT_PROVIDERS.map(({ id, name: label }) => (
            <OptionRow
              key={id}
              label={label}
              mark={<Mark of={`engine:${id}`} />}
              selected={id === draft.provider}
              onPress={() => {
                if (id !== draft.provider) setDraft((now) => ({ ...now, provider: id, model: "" }));
                setSheet(undefined);
              }}
            />
          ))}
        </View>
      </BottomSheet>

      <ConfirmSheet
        open={sheet === "delete"}
        onClose={() => setSheet(undefined)}
        title={`Delete ${draft.name || "this Bot"}?`}
        body="Its automations stop and its thread is removed from your list."
        confirm="Delete"
        danger
        onConfirm={async () => {
          if (existing) await useBots.getState().archiveBot(existing);
          navigation.popTo("Home");
        }}
      />
    </View>
  );
}
