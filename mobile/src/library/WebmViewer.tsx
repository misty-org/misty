import { Spinner } from "@misty-ui/mobile";
import { Directory, File, Paths } from "expo-file-system";
import { useEffect, useState } from "react";
import { View } from "react-native";
import WebView from "react-native-webview";

let count = 0;

const page = `<!doctype html><html><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; media-src file:; style-src 'unsafe-inline'; script-src 'unsafe-inline'">
<style>html,body{margin:0;height:100%;background:transparent}video{width:100%;height:100%;object-fit:contain}</style></head><body>
<video controls autoplay playsinline src="video.webm"></video>
<script>const video=document.querySelector("video"),say=(what)=>window.ReactNativeWebView.postMessage(what);video.addEventListener("error",()=>say("failed"));video.addEventListener("loadedmetadata",()=>say("shown"))</script></body></html>`;

/** A WebM video on iOS, whose own player doesn't know the format but whose web view does. The page is alone with its video. */
export function WebmViewer({
  uri,
  onProblem,
}: {
  uri: string;
  onProblem: (error: unknown) => void;
}) {
  const [at, setAt] = useState<{ page: string; folder: string }>();
  const [shown, setShown] = useState(false);
  useEffect(() => {
    let wanted = true;
    const folder = new Directory(Paths.cache, "videos", `${Date.now()}-${++count}`);
    (async () => {
      folder.create({ intermediates: true });
      await new File(uri).copy(new File(folder, "video.webm"));
      const made = new File(folder, "page.html");
      await made.write(page);
      if (wanted) setAt({ page: made.uri, folder: folder.uri });
    })().catch((error: unknown) => wanted && onProblem(error));
    return () => {
      wanted = false;
      if (folder.exists) folder.delete();
    };
    // It is made once for each address.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [uri]);
  return (
    <View className="flex-1">
      {at ? (
        <WebView
          source={{ uri: at.page }}
          originWhitelist={["file://*"]}
          allowingReadAccessToURL={at.folder}
          onShouldStartLoadWithRequest={({ url }) => url === at.page}
          incognito
          bounces={false}
          allowsInlineMediaPlayback
          allowsFullscreenVideo
          mediaPlaybackRequiresUserAction={false}
          contentInsetAdjustmentBehavior="never"
          onMessage={({ nativeEvent: { data } }) =>
            data === "shown"
              ? setShown(true)
              : onProblem(
                  new Error(
                    "This version of iOS can't play this video. Share a copy to open it in another app.",
                  ),
                )
          }
          onError={() => onProblem(new Error("This file couldn't be opened."))}
          style={{ flex: 1, backgroundColor: "transparent", opacity: shown ? 1 : 0 }}
        />
      ) : null}
      {shown ? null : (
        <View pointerEvents="none" className="absolute inset-0 items-center justify-center">
          <Spinner label="Opening" size="leading" />
        </View>
      )}
    </View>
  );
}
