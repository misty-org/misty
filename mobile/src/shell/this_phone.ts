import { Platform } from "react-native";

export const onAndroid = Platform.OS === "android";
/** What the phone's own system and settings are called where a person reads it. */
export const phoneSystem = onAndroid ? "Android" : "iOS";
export const phoneSettings = onAndroid ? "this phone's settings" : "iPhone Settings";
