import { IconButton } from "@misty-ui/mobile";
import { Keyboard as KeyboardIcon, KeyboardOff } from "lucide-react-native";
import { useEffect, useState } from "react";
import { Keyboard, Platform } from "react-native";

// Android only tells once the keyboard has moved.
const [showing, hiding] =
  Platform.OS === "ios"
    ? (["keyboardWillShow", "keyboardWillHide"] as const)
    : (["keyboardDidShow", "keyboardDidHide"] as const);

/** Hides the phone's keyboard to see more of the page, and brings it back. */
export function KeyboardButton({ onShow }: { onShow: (on: boolean) => void }) {
  const [shown, setShown] = useState(() => Keyboard.isVisible());
  useEffect(() => {
    const shows = Keyboard.addListener(showing, () => setShown(true));
    const hides = Keyboard.addListener(hiding, () => setShown(false));
    return () => {
      shows.remove();
      hides.remove();
    };
  }, []);
  return (
    <IconButton
      label={shown ? "Hide the keyboard" : "Show the keyboard"}
      icon={shown ? KeyboardOff : KeyboardIcon}
      onPress={() => onShow(!shown)}
    />
  );
}
