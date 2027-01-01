import { portraits } from "@misty/live/people/portraits";
import {
  Avatar,
  BottomSheet,
  Button,
  ColorSheet,
  Press,
  roleSwatches,
  SectionHeading,
  Spinner,
  SwatchRow,
  Text,
} from "@misty-ui/mobile";
import { File, Paths } from "expo-file-system";
import { launchImageLibraryAsync } from "expo-image-picker";
import { ImageIcon, Trash2 } from "lucide-react-native";
import { useRef, useState, type ReactNode } from "react";
import { View } from "react-native";
import Svg, { parse } from "react-native-svg";
import { useAttempt } from "./useAttempt";

const outlines = roleSwatches.map((swatch, index) => (index ? swatch : { name: "No outline" }));

/** Changes a picture and the color around it, a person's or a Space's. Each change is kept as it is made. */
export function PictureSheet({
  open,
  onClose,
  title,
  face,
  outline,
  drawn,
  onPicture,
  onOutline,
  onRemove,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  /** How it looks now. */
  face: ReactNode;
  outline?: string;
  /** Offers the drawn faces too, for a person. */
  drawn?: boolean;
  onPicture: (uri: string) => Promise<unknown>;
  onOutline: (color?: string) => Promise<unknown>;
  /** Left out while there is no picture. */
  onRemove?: () => Promise<unknown>;
}) {
  const { busy, problem, attempt, clear } = useAttempt();
  const [mixing, setMixing] = useState(false);
  const [making, setMaking] = useState<string>();
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) clear();
  }
  const pick = async () => {
    const { canceled, assets } = await launchImageLibraryAsync({
      mediaTypes: ["images"],
      allowsEditing: true,
      quality: 0.9,
      exif: false,
    });
    if (!canceled && assets?.[0]) await onPicture(assets[0].uri);
  };
  const made = (png: string) => {
    setMaking(undefined);
    void attempt(async () => {
      if (!png) throw new Error("This portrait couldn't be drawn. Try another one.");
      const file = new File(Paths.cache, "portrait.png");
      await file.write(png, { encoding: "base64" });
      await onPicture(file.uri);
    });
  };
  const working = busy || Boolean(making);
  return (
    <>
      <BottomSheet
        open={open && !mixing}
        onClose={onClose}
        title={title}
        footer={
          <Button
            size="lg"
            variant="primary"
            label="Done"
            disabled={working}
            onPress={onClose}
            className="mx-3 mt-4"
          />
        }
      >
        <View className="items-center gap-3 pb-2">
          <View>
            {face}
            {working ? (
              <View className="absolute inset-0 items-center justify-center rounded-full bg-scrim">
                <Spinner size="leading" color="cream-bright" />
              </View>
            ) : null}
          </View>
          {problem ? (
            <Text size="meta" tone="danger" className="px-6 text-center">
              {problem}
            </Text>
          ) : null}
          <View className="flex-row flex-wrap justify-center gap-2 px-3">
            <Button
              label="Choose a photo"
              icon={ImageIcon}
              disabled={working}
              onPress={() => void attempt(pick)}
            />
            {onRemove ? (
              <Button
                variant="quiet"
                label="Remove picture"
                icon={Trash2}
                disabled={working}
                onPress={() => void attempt(onRemove)}
              />
            ) : null}
          </View>
        </View>
        <SwatchRow
          label="Outline"
          value={outline}
          swatches={outlines}
          onChange={(color) => void attempt(() => onOutline(color))}
          onOther={() => setMixing(true)}
        />
        {drawn ? (
          <View className="pt-2">
            <SectionHeading title="Portraits" />
            <View accessibilityRole="list" className="flex-row flex-wrap justify-center gap-2 px-3">
              {portraits.map((art, index) => (
                <Press
                  key={index}
                  scrolls
                  disabled={working}
                  accessibilityLabel={`Portrait ${index + 1}`}
                  accessibilityHint="Makes it your picture"
                  wash="rounded-full bg-control-active"
                  onPress={() => setMaking(art)}
                >
                  <Avatar id={`${index}`} name="" art={art} size="lg" />
                </Press>
              ))}
            </View>
            {making ? <Drawing key={making} art={making} onMade={made} /> : null}
          </View>
        ) : null}
      </BottomSheet>
      <ColorSheet
        open={open && mixing}
        onClose={() => setMixing(false)}
        title="Outline color"
        value={outline}
        onPick={(color) => onOutline(color)}
      />
    </>
  );
}

const side = 256;

/** Draws a portrait out of sight, and gives it as a PNG. */
function Drawing({ art, onMade }: { art: string; onMade: (png: string) => void }) {
  const drawing = useRef<Svg>(null);
  return (
    <View
      pointerEvents="none"
      style={{ position: "absolute", opacity: 0 }}
      onLayout={() =>
        requestAnimationFrame(() =>
          drawing.current?.toDataURL((png) =>
            onMade(png.replace(/^data:[^,]*,/, "").replace(/\s/g, "")),
          ),
        )
      }
    >
      <Svg ref={drawing} width={side} height={side} viewBox="0 0 64 64">
        {parse(art)?.children}
      </Svg>
    </View>
  );
}
