import { artifactFileScheme, readImageTitle, taskFileScheme } from "@misty/core/tasks/taskWriting";
import { Press, Spinner, Text } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Image } from "expo-image";
import { useEffect, useState } from "react";
import { Linking, View } from "react-native";
import { reasonOf } from "@/state/reason";
import { latest, useLibrary } from "@/state/libraryStore";
import { useSpaceFile } from "@/state/spaceFiles";
import type { PagesNavigation } from "@/app/shell/pages";

type Drawn = { alt: string; title: string };

/** A picture in a task's words: a file of the task, an artifact of its Space, or one on the web. */
export function TaskImage({ url, spaceId, ...drawn }: Drawn & { url: string; spaceId: string }) {
  if (url.startsWith(taskFileScheme))
    return <Attached id={url.slice(taskFileScheme.length)} spaceId={spaceId} {...drawn} />;
  if (url.startsWith(artifactFileScheme))
    return <FromLibrary id={url.slice(artifactFileScheme.length)} spaceId={spaceId} {...drawn} />;
  return (
    <Picture
      uri={url}
      onPress={() => void Linking.openURL(url).catch(() => undefined)}
      {...drawn}
    />
  );
}

/** The addresses that can be drawn. */
export const isDrawn = (url: string) =>
  url.startsWith(taskFileScheme) || url.startsWith(artifactFileScheme) || /^https:\/\//i.test(url);

function Attached({ id, spaceId, ...drawn }: Drawn & { id: string; spaceId: string }) {
  const navigation = useNavigation<PagesNavigation>();
  const name = drawn.alt || "Picture";
  const { uri, problem, retry } = useSpaceFile(spaceId, { id, name });
  return (
    <Picture
      uri={uri}
      problem={problem}
      onRetry={retry}
      onPress={() => navigation.navigate("Attachment", { id, spaceId, name, size: 0 })}
      {...drawn}
    />
  );
}

function FromLibrary({ id, spaceId, ...drawn }: Drawn & { id: string; spaceId: string }) {
  const navigation = useNavigation<PagesNavigation>();
  const file = useLibrary((state) => state.files.find((item) => item.id === id));
  const [uri, setUri] = useState<string>();
  const [problem, setProblem] = useState<string>();
  const [tries, setTries] = useState(0);
  const version = file && latest(file).version;
  const name = file?.name;
  useEffect(() => {
    let shown = true;
    const { load, downloadContent } = useLibrary.getState();
    const work =
      version === undefined || name === undefined
        ? load(spaceId).then(() => undefined)
        : downloadContent(spaceId, id, version, name);
    work.then(
      (got) => {
        if (!shown) return;
        if (got) setUri(got);
        else if (!useLibrary.getState().files.some((item) => item.id === id))
          setProblem("This artifact is gone.");
      },
      (reason) => shown && setProblem(reasonOf(reason)),
    );
    return () => void (shown = false);
  }, [id, name, spaceId, tries, version]);
  const retry = () => {
    setProblem(undefined);
    setTries((count) => count + 1);
  };
  return (
    <Picture
      uri={uri}
      problem={problem}
      onRetry={retry}
      onPress={() => navigation.navigate("File", { id })}
      {...drawn}
    />
  );
}

function Picture({
  uri,
  problem,
  onRetry,
  onPress,
  alt,
  title,
}: Drawn & { uri?: string; problem?: string; onRetry?: () => void; onPress: () => void }) {
  const [shape, setShape] = useState(1.5);
  const [failed, setFailed] = useState(false);
  const { width, caption } = readImageTitle(title);
  const wrong = problem ?? (failed ? "This picture can’t be shown." : undefined);
  return (
    <View style={{ width: width ?? "100%", maxWidth: "100%" }} className="gap-1">
      <Press
        accessibilityRole="imagebutton"
        accessibilityLabel={alt || caption || "Picture"}
        wash="rounded-lg bg-control-active"
        className="overflow-hidden rounded-lg bg-row-hover"
        style={{ aspectRatio: shape, maxHeight: 480 }}
        onPress={wrong && onRetry ? onRetry : onPress}
      >
        {uri && !failed ? (
          <Image
            source={{ uri }}
            contentFit="contain"
            style={{ width: "100%", height: "100%" }}
            onLoad={({ source }) =>
              source.width && source.height && setShape(source.width / source.height)
            }
            onError={() => setFailed(true)}
          />
        ) : (
          <View className="flex-1 items-center justify-center p-3">
            {wrong ? (
              <Text
                size="meta"
                tone="muted"
                className="text-center"
              >{`${wrong}${onRetry ? " Press to try again." : ""}`}</Text>
            ) : (
              <Spinner label="Opening the picture" />
            )}
          </View>
        )}
      </Press>
      {caption ? (
        <Text size="meta" tone="muted" className="text-center">
          {caption}
        </Text>
      ) : null}
    </View>
  );
}
