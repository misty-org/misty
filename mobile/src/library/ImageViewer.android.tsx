import { Image } from "expo-image";
import { useState } from "react";
import { View } from "react-native";
import { ZoomList } from "./ZoomList";

/** A picture, fitted to the page and zoomed with two fingers. */
export function ImageViewer({ uri, name }: { uri: string; name: string }) {
  const [size, setSize] = useState<{ width: number; height: number }>();
  return (
    <View className="flex-1" onLayout={({ nativeEvent: { layout } }) => setSize({ width: layout.width, height: layout.height })}>
      {size ? (
        <ZoomList
          most={5}
          data={[uri]}
          showsVerticalScrollIndicator={false}
          renderItem={() => <Image source={uri} accessibilityLabel={name} allowDownscaling={false} style={size} contentFit="contain" />}
        />
      ) : null}
    </View>
  );
}
