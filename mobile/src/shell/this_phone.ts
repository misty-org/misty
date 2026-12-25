import { Platform } from "react-native";

export const onAndroid = Platform.OS === "android";
export const onPad = Platform.OS === "ios" && Platform.isPad;
/** What this device is called where a person reads it: "this phone", "this iPad". */
export const phoneWord = onPad ? "iPad" : "phone";
/** The name it goes by in the account until someone gives it another. */
export const phoneName = onAndroid ? "Android phone" : onPad ? "iPad" : "iPhone";
/** What the phone's own system and settings are called where a person reads it. */
export const phoneSystem = onAndroid ? "Android" : onPad ? "iPadOS" : "iOS";
export const phoneSettings = onAndroid ? "this phone's settings" : `${phoneName} Settings`;
