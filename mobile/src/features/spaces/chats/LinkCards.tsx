import { LinkCard } from "@misty-ui/mobile";
import { extractLinks } from "@misty/live/spaces/messageLinks";
import { useEffect, useMemo, useState } from "react";
import { Linking, View } from "react-native";
import { knownPreview, previewOf, useLinkCards } from "@/state/linkPreviews";

/** The pages behind the links in some words. A page that says nothing about itself has no card. */
export function LinkCards({ text, onHold }: { text: string; onHold?: () => void }) {
  const on = useLinkCards((state) => state.on);
  const links = useMemo(() => (on ? extractLinks(text) : []), [on, text]);
  if (!links.length) return null;
  return (
    <View className="gap-1.5">
      {links.map((url) => (
        <Card key={url} url={url} onHold={onHold} />
      ))}
    </View>
  );
}

function Card({ url, onHold }: { url: string; onHold?: () => void }) {
  const [preview, setPreview] = useState(() => knownPreview(url));
  useEffect(() => {
    let gone = false;
    if (preview === undefined) void previewOf(url).then((next) => !gone && setPreview(next));
    return () => {
      gone = true;
    };
  }, [preview, url]);
  if (!preview) return null;
  return (
    <View className="pt-1">
      <LinkCard
        site={preview.siteName}
        title={preview.title || url}
        line={preview.description}
        picture={preview.image ?? undefined}
        onPress={() => void Linking.openURL(url)}
        onLongPress={onHold}
      />
    </View>
  );
}
