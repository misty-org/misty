import { forgeLabelTone } from "@misty/core/git/forgeWords";
import { Badge } from "@misty-ui/mobile";
import { View } from "react-native";

/** Labels in the colors their repository gives them. */
export function ForgeLabels({
  labels,
  colors,
  most,
}: {
  labels: readonly string[];
  colors?: Record<string, string>;
  most?: number;
}) {
  const rest = most ? labels.length - most : 0;
  return (
    <>
      {labels.slice(0, most).map((label) => {
        const color = colors?.[label]?.replace("#", "");
        return (
          <Badge
            key={label}
            label={label}
            tone={color ? undefined : forgeLabelTone(label)}
            mark={
              color ? (
                <View className="size-2 rounded-full" style={{ backgroundColor: `#${color}` }} />
              ) : undefined
            }
          />
        );
      })}
      {rest > 0 ? <Badge label={`+${rest}`} /> : null}
    </>
  );
}
