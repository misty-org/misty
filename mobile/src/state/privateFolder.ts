import { Directory, Paths } from "expo-file-system";

const android = process.env.EXPO_OS === "android";

/**
 * Where the app keeps files that a person shouldn't meet outside Misty. iOS can show the Documents folder in its Files
 * app, so nothing of Misty's own is in there. Android shows that folder to nobody.
 */
export const privateFolder = android ? Paths.document : new Directory(Paths.document.parentDirectory, "Library", "Application Support");
