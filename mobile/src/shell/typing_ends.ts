import { useEffect } from "react";
import { Platform, TextInput, findNodeHandle } from "react-native";
import { KeyboardEvents } from "react-native-keyboard-controller";

/** Android's Back hides the keyboard but stays in the field, which then can't bring it up again. Hiding it ends typing, as on iOS. */
export function useTypingEnds() {
  useEffect(() => {
    if (Platform.OS !== "android") return;
    const hides = KeyboardEvents.addListener("keyboardDidHide", ({ target }) => {
      const field = TextInput.State.currentlyFocusedInput();
      // Another field may have taken over, such as one in a sheet.
      if (field && findNodeHandle(field) === target) field.blur();
    });
    return () => hides.remove();
  }, []);
}
