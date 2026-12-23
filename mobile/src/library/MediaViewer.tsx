import { Image } from "expo-image";
import { VideoView, useVideoPlayer } from "expo-video";
import { useState } from "react";
import { ScrollView, View } from "react-native";

/** A picture, fitted to the page and zoomed with two fingers. */
export function ImageViewer({ uri, name }: { uri: string; name: string }) {
  const [size, setSize] = useState<{ width: number; height: number }>();
  return (
    <ScrollView
      className="flex-1"
      minimumZoomScale={1}
      maximumZoomScale={5}
      centerContent
      showsHorizontalScrollIndicator={false}
      showsVerticalScrollIndicator={false}
      onLayout={({ nativeEvent: { layout } }) => setSize({ width: layout.width, height: layout.height })}
    >
      {size ? <Image source={uri} accessibilityLabel={name} style={size} contentFit="contain" /> : null}
    </ScrollView>
  );
}

/** A video or a recording. It plays as it opens, with the system's own controls. */
export function VideoViewer({ uri }: { uri: string }) {
  const player = useVideoPlayer(uri, (made) => made.play());
  return (
    <View className="flex-1 justify-center">
      <VideoView player={player} contentFit="contain" style={{ flex: 1 }} />
    </View>
  );
}
