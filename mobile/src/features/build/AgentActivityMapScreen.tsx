import { helperName } from "@misty/agent-kit/turns/turnBody";
import {
  Badge,
  Button,
  ChoiceGroup,
  EmptyState,
  GroupRow,
  Icon,
  IconButton,
  PageHeader,
  Press,
  RowGroup,
  SectionHeading,
  StateMark,
  Text,
  useThemeColor,
  type ItemTone,
  type RunState,
} from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import {
  ArrowRight,
  Bot,
  MessageSquare,
  Monitor,
  Pause,
  Play,
  Radio,
  RefreshCw,
  SkipBack,
  SkipForward,
  User,
  Waypoints,
} from "lucide-react-native";
import { useCallback, useEffect, useMemo, useState } from "react";
import { ScrollView, View, type GestureResponderEvent } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useBots } from "@/state/botStore";
import { isBotThread, useStore } from "@/state/store";
import { readTurn, stateOf } from "@/state/turnReading";
import type { PagesNavigation } from "@/app/shell/pages";

type MobileTab = "floors" | "messages";
type MobileEventKind = "spawn" | "message" | "reply" | "host_relay" | "status";
type MobileSpeed = 0.5 | 1 | 2 | 5;
type MobileRole = "thread" | "worker" | "bot" | "coordinator";

type MobileCommEvent = {
  id: string;
  atMs: number;
  kind: MobileEventKind;
  fromId: string;
  fromLabel: string;
  fromHostId: string;
  toId?: string;
  toLabel?: string;
  toHostId?: string;
  summary: string;
  body?: string;
};
type MobileDesk = {
  id: string;
  label: string;
  role: MobileRole;
  hostId: string;
  state: RunState;
  detail: string;
  messageCount: number;
  conversationId?: string;
  botId?: string;
};
type MobileEdge = {
  id: string;
  fromLabel: string;
  toLabel: string;
  crossHost: boolean;
  messages: MobileCommEvent[];
  lastAtMs: number;
};

const SPEEDS: readonly MobileSpeed[] = [0.5, 1, 2, 5];
const ROLE_META: Record<MobileRole, { label: string; tone: ItemTone }> = {
  coordinator: { label: "Coordinator", tone: "violet" },
  bot: { label: "Bot", tone: "teal" },
  worker: { label: "Worker", tone: "blue" },
  thread: { label: "Thread", tone: "sand" },
};
const KIND_META: Record<MobileEventKind, { label: string; tone: ItemTone }> = {
  spawn: { label: "Spawn", tone: "violet" },
  message: { label: "Message", tone: "blue" },
  reply: { label: "Reply", tone: "green" },
  host_relay: { label: "Host relay", tone: "orange" },
  status: { label: "Status", tone: "amber" },
};
const clockFmt = new Intl.DateTimeFormat(undefined, {
  hour: "2-digit",
  minute: "2-digit",
  second: "2-digit",
});
const fmtClock = (ms: number) =>
  Number.isFinite(ms) && ms > 0 ? clockFmt.format(new Date(ms)) : "--:--:--";
const pairKey = (a: string, b: string) => (a < b ? `${a}::${b}` : `${b}::${a}`);

/** Phone-sized Agent Activity Map with computer floors, message edges, and replay scrubber. */
export function AgentActivityMapScreen() {
  const navigation = useNavigation<PagesNavigation>();
  const { bottom } = useSafeAreaInsets();
  const computers = useStore((state) => state.computers);
  const conversations = useStore((state) => state.conversations);
  const bots = useBots((state) => state.bots);
  const exchanges = useBots((state) => state.exchanges);

  const [tab, setTab] = useState<MobileTab>("floors");
  const [expandedEdgeId, setExpandedEdgeId] = useState<string | null>(null);
  const [playing, setPlaying] = useState(false);
  const [followLive, setFollowLive] = useState(true);
  const [speed, setSpeed] = useState<MobileSpeed>(1);
  const [playheadMs, setPlayheadMs] = useState(() => Date.now());
  const [trackWidth, setTrackWidth] = useState(0);

  const workingColor = useThemeColor("state-working");
  const doneColor = useThemeColor("state-done");
  const borderColor = useThemeColor("charcoal-border");
  const hoverColor = useThemeColor("charcoal-hover");
  const brightColor = useThemeColor("cream-bright");
  const tickPalette: Record<MobileEventKind, string> = {
    spawn: useThemeColor("tone-violet"),
    message: useThemeColor("tone-blue"),
    reply: useThemeColor("tone-green"),
    host_relay: useThemeColor("tone-orange"),
    status: useThemeColor("tone-amber"),
  };

  const refresh = useCallback(() => {
    void useStore
      .getState()
      .loadAll()
      .catch(() => undefined);
    void useBots
      .getState()
      .load()
      .catch(() => undefined);
  }, []);

  useEffect(() => {
    refresh();
  }, [refresh]);

  const botsById = useMemo(() => new Map(bots.map((bot) => [bot.id, bot])), [bots]);

  const events = useMemo<MobileCommEvent[]>(() => {
    const out: MobileCommEvent[] = [];
    for (const ex of exchanges) {
      const fromBot = ex.from_bot_id ? botsById.get(ex.from_bot_id) : undefined;
      const toBot = botsById.get(ex.to_bot_id);
      const fromId = ex.from_bot_id || `chat:${ex.from_job_id || ex.id}`;
      const fromHostId = fromBot?.default_device_id || ex.device_id || "unknown";
      const toHostId = toBot?.default_device_id || ex.device_id || "unknown";
      const createdAt = Date.parse(ex.created_at) || Date.now();
      out.push({
        id: `ex:${ex.id}:ask`,
        atMs: createdAt,
        kind: fromHostId !== toHostId ? "host_relay" : "message",
        fromId,
        fromLabel: fromBot?.name || (ex.from_bot_id ? ex.from_bot_id : "Thread chat"),
        fromHostId,
        toId: ex.to_bot_id,
        toLabel: toBot?.name || ex.to_bot_id,
        toHostId,
        summary: ex.prompt.trim() || (ex.kind === "delegate" ? "Delegated job" : "Asked Bot"),
        body: ex.prompt,
      });
      if (ex.response?.trim() || ex.finished_at) {
        const finishedAt = ex.finished_at
          ? Math.max(createdAt + 1, Date.parse(ex.finished_at) || createdAt + 1_000)
          : createdAt + Math.max(1, ex.working_seconds) * 1_000;
        out.push({
          id: `ex:${ex.id}:reply`,
          atMs: finishedAt,
          kind: ex.response?.trim() ? "reply" : "status",
          fromId: ex.to_bot_id,
          fromLabel: toBot?.name || ex.to_bot_id,
          fromHostId: toHostId,
          toId: fromId,
          toLabel: fromBot?.name || (ex.from_bot_id ? ex.from_bot_id : "Thread chat"),
          toHostId: fromHostId,
          summary: ex.response?.trim() || `Exchange ${ex.state}`,
          body: ex.response || undefined,
        });
      }
    }
    for (const conv of conversations) {
      for (const turn of conv.turns) {
        const reading = readTurn(turn);
        for (const helper of reading.view?.helpers ?? []) {
          out.push({
            id: `helper:${turn.run.id}:${helper.id}`,
            atMs: reading.at || Date.parse(conv.updated_at) || Date.now(),
            kind: "spawn",
            fromId: conv.id,
            fromLabel: conv.title || "Thread",
            fromHostId: conv.device_id || "unknown",
            toId: `${conv.id}:${helper.id}`,
            toLabel: helperName(helper),
            toHostId: conv.device_id || "unknown",
            summary: helper.title || "Started helper worker",
          });
        }
      }
    }
    return out.sort((a, b) => a.atMs - b.atMs || a.id.localeCompare(b.id));
  }, [botsById, conversations, exchanges]);

  const earliestMs = events.length > 0 ? events[0]!.atMs : playheadMs;
  const latestMs = events.length > 0 ? events[events.length - 1]!.atMs : playheadMs;
  const spanMs = Math.max(1, latestMs - earliestMs);
  const activePlayhead = followLive
    ? latestMs
    : Math.max(earliestMs, Math.min(latestMs, playheadMs));

  useEffect(() => {
    if (!playing || events.length === 0) return;
    const timer = setInterval(() => {
      setPlayheadMs((prev) => {
        const next = Math.min(latestMs, prev + Math.max(250, Math.round((spanMs / 60) * speed)));
        if (next >= latestMs) setPlaying(false);
        return next;
      });
    }, 140);
    return () => clearInterval(timer);
  }, [events.length, latestMs, playing, spanMs, speed]);

  const visibleEvents = useMemo(
    () => events.filter((event) => event.atMs <= activePlayhead),
    [activePlayhead, events],
  );

  const { floors, edges } = useMemo(() => {
    const counts = new Map<string, number>();
    const edgeMap = new Map<string, MobileEdge>();
    for (const event of visibleEvents) {
      if (!event.toId) continue;
      counts.set(event.fromId, (counts.get(event.fromId) ?? 0) + 1);
      counts.set(event.toId, (counts.get(event.toId) ?? 0) + 1);
      const key = pairKey(event.fromId, event.toId);
      const existing = edgeMap.get(key);
      const crossHost = Boolean(event.toHostId && event.toHostId !== event.fromHostId);
      if (existing) {
        existing.messages.push(event);
        existing.lastAtMs = event.atMs;
        existing.crossHost = existing.crossHost || crossHost;
      } else {
        edgeMap.set(key, {
          id: key,
          fromLabel: event.fromLabel,
          toLabel: event.toLabel || event.toId,
          crossHost,
          messages: [event],
          lastAtMs: event.atMs,
        });
      }
    }

    const desksByHost = new Map<string, MobileDesk[]>();
    const pushDesk = (desk: MobileDesk) => {
      const list = desksByHost.get(desk.hostId) ?? [];
      list.push(desk);
      desksByHost.set(desk.hostId, list);
    };

    for (const bot of bots) {
      if (bot.archived_at) continue;
      const conv = conversations.find((item) => item.id === bot.thread_id);
      pushDesk({
        id: bot.id,
        label: bot.name,
        role: bot.is_lead ? "coordinator" : "bot",
        hostId: bot.default_device_id || "unknown",
        state: conv ? stateOf(conv) : "idle",
        detail: bot.instructions || bot.model || bot.provider,
        messageCount: counts.get(bot.id) ?? 0,
        conversationId: bot.thread_id,
        botId: bot.id,
      });
    }
    for (const conv of conversations) {
      if (isBotThread(conv)) continue;
      pushDesk({
        id: conv.id,
        label: conv.title || "Thread",
        role: "thread",
        hostId: conv.device_id || "unknown",
        state: stateOf(conv),
        detail: conv.branch || conv.engine_id,
        messageCount: counts.get(conv.id) ?? 0,
        conversationId: conv.id,
      });
    }

    const known = new Set(computers.map((item) => item.id));
    const list = computers.map((computer) => ({
      id: computer.id,
      name: computer.name,
      online: computer.online,
      desks: desksByHost.get(computer.id) ?? [],
    }));
    for (const [hostId, desks] of desksByHost.entries()) {
      if (!known.has(hostId) && desks.length > 0) {
        list.push({
          id: hostId,
          name: hostId === "unknown" ? "Unassigned computer" : hostId,
          online: true,
          desks,
        });
      }
    }
    return { floors: list, edges: [...edgeMap.values()].sort((a, b) => b.lastAtMs - a.lastAtMs) };
  }, [bots, computers, conversations, visibleEvents]);

  const ratio =
    events.length <= 1 ? 1 : Math.max(0, Math.min(1, (activePlayhead - earliestMs) / spanMs));

  const stepBy = (direction: -1 | 1) => {
    if (events.length === 0) return;
    setPlaying(false);
    setFollowLive(false);
    if (direction < 0) {
      const prev = [...events].reverse().find((item) => item.atMs < activePlayhead);
      setPlayheadMs(prev ? prev.atMs : events[0]!.atMs);
    } else {
      const next = events.find((item) => item.atMs > activePlayhead);
      setPlayheadMs(next ? next.atMs : latestMs);
    }
  };

  const handleScrub = (event: GestureResponderEvent) => {
    if (events.length === 0 || trackWidth <= 0) return;
    const x = Math.max(0, Math.min(trackWidth, event.nativeEvent.locationX));
    setPlaying(false);
    setFollowLive(false);
    setPlayheadMs(Math.round(earliestMs + (x / trackWidth) * spanMs));
  };

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Activity map"
        line={`${floors.length} computers, ${edges.length} pairs`}
        onBack={navigation.goBack}
        actions={<IconButton label="Refresh activity map" icon={RefreshCw} onPress={refresh} />}
      />

      <View className="px-4 py-2">
        <ChoiceGroup<MobileTab>
          label="Activity map view"
          value={tab}
          onChange={setTab}
          options={[
            { value: "floors", label: "Floors" },
            { value: "messages", label: "Messages", count: edges.length },
          ]}
        />
      </View>

      <ScrollView className="flex-1" contentContainerClassName="gap-4 pb-6">
        {tab === "floors" ? (
          floors.length === 0 ? (
            <EmptyState title="No computers or agents yet" />
          ) : (
            floors.map((floor, index) => (
              <View key={floor.id} className="gap-1">
                <SectionHeading
                  title={`Floor ${index + 1}, ${floor.name}`}
                  count={floor.desks.length}
                  end={
                    <Badge
                      label={floor.online ? "Online" : "Offline"}
                      tone={floor.online ? "green" : undefined}
                    />
                  }
                />
                {floor.desks.length === 0 ? (
                  <Text size="meta" tone="muted" className="px-4 py-1">
                    No active desks on this computer.
                  </Text>
                ) : (
                  <RowGroup>
                    {floor.desks.map((desk) => (
                      <GroupRow
                        key={desk.id}
                        icon={
                          desk.role === "bot" || desk.role === "coordinator"
                            ? Bot
                            : desk.role === "worker"
                              ? Waypoints
                              : User
                        }
                        label={desk.label}
                        line={desk.detail}
                        end={
                          <View className="flex-row items-center gap-2">
                            <Badge
                              label={ROLE_META[desk.role].label}
                              tone={ROLE_META[desk.role].tone}
                            />
                            {desk.messageCount > 0 ? (
                              <Text size="caption" tone="muted">{`${desk.messageCount}`}</Text>
                            ) : null}
                            <StateMark state={floor.online ? desk.state : "idle"} />
                          </View>
                        }
                        onPress={
                          desk.botId
                            ? () => navigation.navigate("Bot", { id: desk.botId! })
                            : desk.conversationId
                              ? () =>
                                  navigation.navigate("Conversation", { id: desk.conversationId! })
                              : undefined
                        }
                      />
                    ))}
                  </RowGroup>
                )}
              </View>
            ))
          )
        ) : edges.length === 0 ? (
          <EmptyState title="No agent messages recorded yet" />
        ) : (
          <View className="gap-3 px-3">
            {edges.map((edge) => {
              const expanded = expandedEdgeId === edge.id;
              const latest = edge.messages[edge.messages.length - 1];
              return (
                <View key={edge.id} className="gap-2 overflow-hidden rounded-xl bg-row-hover p-3">
                  <Press
                    accessibilityLabel={`${edge.fromLabel} and ${edge.toLabel}, ${edge.messages.length} messages`}
                    onPress={() => setExpandedEdgeId(expanded ? null : edge.id)}
                    className="gap-1.5"
                  >
                    <View className="flex-row items-center justify-between gap-2">
                      <View className="min-w-0 flex-1 flex-row items-center gap-1.5">
                        <Icon icon={MessageSquare} size="detail" color="cream-muted" />
                        <Text oneLine weight="medium" tone="bright" className="shrink">
                          {edge.fromLabel}
                        </Text>
                        <Icon icon={ArrowRight} size="detail" color="cream-muted" />
                        <Text oneLine weight="medium" tone="default" className="shrink">
                          {edge.toLabel}
                        </Text>
                      </View>
                      <Badge label={String(edge.messages.length)} />
                    </View>
                    <View className="flex-row items-center justify-between gap-2">
                      <Text oneLine size="meta" tone="muted" className="flex-1">
                        {latest?.summary || "Agent exchange"}
                      </Text>
                      {edge.crossHost ? <Badge label="Relay" tone="orange" /> : null}
                    </View>
                  </Press>
                  {expanded ? (
                    <View
                      className="gap-2 pt-2"
                      style={{ borderTopWidth: 1, borderTopColor: borderColor }}
                    >
                      {edge.messages.map((msg) => (
                        <View key={msg.id} className="gap-1 rounded-lg bg-charcoal-bg p-2.5">
                          <View className="flex-row items-center justify-between gap-2">
                            <Badge
                              label={KIND_META[msg.kind].label}
                              tone={KIND_META[msg.kind].tone}
                            />
                            <Text size="caption" tone="muted">
                              {fmtClock(msg.atMs)}
                            </Text>
                          </View>
                          <Text
                            size="caption"
                            weight="medium"
                            tone="bright"
                          >{`${msg.fromLabel} to ${msg.toLabel || "agent"}`}</Text>
                          <Text size="meta" tone="default">
                            {msg.body || msg.summary}
                          </Text>
                        </View>
                      ))}
                    </View>
                  ) : null}
                </View>
              );
            })}
          </View>
        )}
      </ScrollView>

      <View
        style={{
          paddingBottom: Math.max(bottom, 12),
          borderTopWidth: 1,
          borderTopColor: borderColor,
        }}
        className="gap-2 bg-charcoal-card px-4 pt-2.5"
      >
        <View className="flex-row items-center justify-between">
          <View className="flex-row items-center gap-1.5">
            <Icon icon={Monitor} size="detail" color="cream-muted" />
            <Text size="caption" tone="muted">
              {events.length > 0 ? `Event ${visibleEvents.length} / ${events.length}` : "No events"}
            </Text>
          </View>
          <Text size="caption" tone="default">
            {fmtClock(activePlayhead)}
          </Text>
        </View>

        <Press
          accessibilityRole="adjustable"
          accessibilityLabel="Replay timeline"
          onPress={handleScrub}
          onLayout={(event) => setTrackWidth(event.nativeEvent.layout.width)}
          className="h-7 justify-center"
        >
          <View className="h-1.5 w-full rounded-full" style={{ backgroundColor: hoverColor }}>
            <View
              className="h-full rounded-full"
              style={{
                width: `${ratio * 100}%`,
                backgroundColor: followLive ? doneColor : workingColor,
              }}
            />
            {events.slice(0, 60).map((event) => {
              const pct =
                events.length <= 1
                  ? 100
                  : Math.max(0, Math.min(100, ((event.atMs - earliestMs) / spanMs) * 100));
              return (
                <View
                  key={event.id}
                  className="absolute -top-0.5 h-2.5 w-0.5 rounded-full"
                  style={{ left: `${pct}%`, backgroundColor: tickPalette[event.kind] }}
                />
              );
            })}
          </View>
          {events.length > 0 ? (
            <View
              className="absolute size-3 rounded-full"
              style={{ left: Math.max(0, trackWidth * ratio - 6), backgroundColor: brightColor }}
            />
          ) : null}
        </Press>

        <View className="flex-row items-center justify-between gap-2">
          <View className="flex-row items-center gap-1">
            <IconButton
              label="Step back"
              icon={SkipBack}
              disabled={events.length === 0 || visibleEvents.length <= 1}
              onPress={() => stepBy(-1)}
            />
            <IconButton
              label={playing ? "Pause replay" : "Play replay"}
              icon={playing ? Pause : Play}
              variant={playing ? "primary" : "secondary"}
              disabled={events.length === 0}
              onPress={() => {
                if (playing) setPlaying(false);
                else if (events.length > 0) {
                  setFollowLive(false);
                  setPlayheadMs((prev) => (prev >= latestMs || followLive ? earliestMs : prev));
                  setPlaying(true);
                }
              }}
            />
            <IconButton
              label="Step forward"
              icon={SkipForward}
              disabled={events.length === 0 || visibleEvents.length >= events.length}
              onPress={() => stepBy(1)}
            />
          </View>
          <View className="flex-row items-center gap-1.5">
            <Button
              size="sm"
              variant="secondary"
              label={`${speed}x`}
              onPress={() => setSpeed(SPEEDS[(SPEEDS.indexOf(speed) + 1) % SPEEDS.length]!)}
            />
            <Button
              size="sm"
              variant={followLive ? "primary" : "secondary"}
              icon={Radio}
              label={followLive ? "Live" : "Follow live"}
              onPress={() => {
                const next = !followLive;
                setFollowLive(next);
                if (next) {
                  setPlaying(false);
                  setPlayheadMs(latestMs);
                }
              }}
            />
          </View>
        </View>
      </View>
    </View>
  );
}
