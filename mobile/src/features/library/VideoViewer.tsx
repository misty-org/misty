import { VideoView, useVideoPlayer } from "expo-video";
import { View } from "react-native";

/** A video or a recording. It plays as it opens, with the system's own controls. */
export function VideoViewer({ uri }: { uri: string }) {
  const player = useVideoPlayer(uri, (made) => made.play());
  return (
    <View className="flex-1 justify-center">
      <VideoView player={player} contentFit="contain" style={{ flex: 1 }} />
    </View>
  );
}
