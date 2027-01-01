import { Spinner, useThemeColor } from "@misty-ui/mobile";
import { Asset } from "expo-asset";
import { useEffect, useImperativeHandle, useMemo, useRef, useState, type Ref } from "react";
import { View } from "react-native";
import WebView from "react-native-webview";
import { showKeyboard } from "./showKeyboard";

export interface PackedPageHandle {
  /** Calls one of the page's own functions. */
  run(what: string, ...values: unknown[]): void;
  /** Brings up the keyboard for the field that has focus in the page. */
  type(): void;
}

/** The app's colors by the CSS variables that packed pages use. */
export function useAppColors() {
  const colors = {
    "--app-background": useThemeColor("charcoal-bg"),
    "--app-raised": useThemeColor("charcoal-card"),
    "--app-line": useThemeColor("charcoal-border"),
    "--app-line-strong": useThemeColor("charcoal-border-strong"),
    "--app-ink": useThemeColor("cream"),
    "--app-ink-quiet": useThemeColor("cream-muted"),
    "--app-hover": useThemeColor("charcoal-hover"),
    "--app-press": useThemeColor("charcoal-hover"),
    "--app-added": useThemeColor("tone-added"),
    "--app-removed": useThemeColor("tone-removed"),
  };
  const said = JSON.stringify(colors);
  return useMemo(() => JSON.parse(said) as Record<string, string>, [said]);
}

/** A page packed into the app. It has no other files and no network, and its links go to the app. */
export function PackedPage<Told>({
  ref,
  page,
  shown,
  onHear,
  onEnded,
  onProblem,
}: {
  ref?: Ref<PackedPageHandle>;
  /** Left out while there is nothing to show in it yet. */
  page?: number;
  /** It said that it is ready to be seen. */
  shown: boolean;
  onHear: (told: Told) => void;
  /** The phone ended the page to save memory, so it starts again. */
  onEnded: () => void;
  onProblem: (error: Error) => void;
}) {
  const web = useRef<WebView<object>>(null);
  const [address, setAddress] = useState<string>();
  /** Counts the web views. Android can't use one again after its page was ended. */
  const [life, setLife] = useState(0);
  useImperativeHandle(
    ref,
    () => ({
      run: (what, ...values) =>
        web.current?.injectJavaScript(
          `window.misty.${what}(${values.map((value) => JSON.stringify(value ?? null)).join(", ")}); true;`,
        ),
      type: () => {
        web.current?.requestFocus();
        showKeyboard();
      },
    }),
    [],
  );
  useEffect(() => {
    if (page === undefined) return;
    let wanted = true;
    const fail = () => wanted && onProblem(new Error("This file couldn't be opened."));
    Asset.fromModule(page)
      .downloadAsync()
      .then(({ localUri }) => (wanted && localUri ? setAddress(localUri) : fail()))
      .catch(fail);
    return () => {
      wanted = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [page]);
  return (
    <View className="flex-1 bg-charcoal-bg">
      {address ? (
        <WebView<object>
          key={life}
          ref={web}
          source={{ uri: address }}
          originWhitelist={["file://*"]}
          allowingReadAccessToURL={address}
          allowFileAccess
          // The page never leaves itself.
          onShouldStartLoadWithRequest={({ url }) => url === address || url === "about:blank"}
          setSupportMultipleWindows={false}
          incognito
          scrollEnabled={false}
          bounces={false}
          allowsLinkPreview={false}
          allowsInlineMediaPlayback
          hideKeyboardAccessoryView
          keyboardDisplayRequiresUserAction={false}
          contentInsetAdjustmentBehavior="never"
          webviewDebuggingEnabled={__DEV__}
          textZoom={100}
          overScrollMode="never"
          onMessage={({ nativeEvent }) => onHear(JSON.parse(nativeEvent.data) as Told)}
          onContentProcessDidTerminate={() => {
            onEnded();
            web.current?.reload();
          }}
          onRenderProcessGone={() => {
            onEnded();
            setLife((count) => count + 1);
          }}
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
