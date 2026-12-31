import { Badge, Button, Icon, Notice, RowGroup, SwitchRow, Text } from "@misty-ui/mobile";
import { useIsFocused } from "@react-navigation/native";
import { Lock, RefreshCw } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Image, View } from "react-native";
import { reasonOf } from "@/model/reason";
import { useBots } from "@/model/botStore";
import { useStore } from "@/model/store";

/** What the Bot's browser shows on its computer right now. Pages to sign in on are never shown. */
export function WatchCard({ botId, deviceId }: { botId: string; deviceId: string }) {
  const computer = useStore((state) => state.computers.find((item) => item.id === deviceId));
  const frame = useBots((state) => state.watchFrames[botId]);
  const [watching, setWatching] = useState(false);
  const [looking, setLooking] = useState(false);
  const [problem, setProblem] = useState<string>();
  const focused = useIsFocused();
  const online = Boolean(computer?.online);

  const look = async () => {
    setLooking(true);
    try {
      await useBots.getState().refreshWatchFrame(botId, deviceId);
      setProblem(undefined);
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setLooking(false);
    }
  };

  useEffect(() => {
    if (!watching || !online || !focused) return;
    let stopped = false;
    let timer: ReturnType<typeof setTimeout>;
    // The next picture is asked for once the last one is here, so a slow line doesn't pile them up.
    const next = async () => {
      try {
        await useBots.getState().refreshWatchFrame(botId, deviceId);
        if (!stopped) setProblem(undefined);
      } catch (reason) {
        if (!stopped) setProblem(reasonOf(reason));
      }
      if (!stopped) timer = setTimeout(() => void next(), 4000);
    };
    void next();
    return () => {
      stopped = true;
      clearTimeout(timer);
    };
  }, [botId, deviceId, focused, online, watching]);

  if (!deviceId)
    return (
      <Text size="meta" tone="muted" className="px-4">
        This Bot has no usual computer. While a job runs, its browser can be watched here.
      </Text>
    );
  return (
    <View className="gap-3">
      <RowGroup
        note={
          online
            ? undefined
            : `${computer?.name ?? "Its computer"} is asleep or offline, so there is nothing to watch.`
        }
      >
        <SwitchRow
          label="Watch"
          line={computer ? `On ${computer.name}` : undefined}
          on={watching && online}
          disabled={!online}
          onChange={setWatching}
        />
      </RowGroup>
      {problem ? <Notice tone="error" message={problem} className="mx-3" /> : null}
      {watching && online ? (
        <View className="mx-3 gap-2.5 rounded-xl bg-row-hover p-3">
          <View className="flex-row items-center gap-2">
            <Text weight="medium" oneLine className="min-w-0 flex-1">
              {frame?.title || "Nothing open"}
            </Text>
            {frame ? <Badge label={new Date(frame.captured_at).toLocaleTimeString()} /> : null}
          </View>
          {!frame ? (
            <Text size="meta" tone="muted">
              This Bot has no page open right now.
            </Text>
          ) : frame.is_signin_page ? (
            <View className="flex-row items-center gap-2">
              <Icon icon={Lock} size="detail" />
              <Text
                size="meta"
                tone="muted"
                className="min-w-0 flex-1"
              >{`This is a page to sign in on, so it isn't shown. Sign in on ${computer?.name ?? "that computer"}.`}</Text>
            </View>
          ) : frame.png_base64 ? (
            <Image
              accessibilityLabel={frame.title || "The Bot's browser"}
              source={{ uri: `data:image/png;base64,${frame.png_base64}` }}
              className="h-52 w-full rounded-lg bg-charcoal-bg"
              resizeMode="contain"
            />
          ) : null}
          {frame?.url && !frame.is_signin_page ? (
            <Text size="caption" tone="muted" oneLine>
              {frame.url}
            </Text>
          ) : null}
          <Button
            size="sm"
            icon={RefreshCw}
            label="Look again"
            busy={looking}
            className="self-start"
            onPress={() => void look()}
          />
        </View>
      ) : null}
    </View>
  );
}
