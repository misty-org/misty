import { requireNativeModule } from "expo";

const keyboard = requireNativeModule<{ show(): Promise<void> }>("MistyKeyboard");

export const showKeyboard = () => void keyboard.show();
