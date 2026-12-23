const ignore = () => undefined;

/**
 * Has the keyboard start again when the app gives a field other words than were typed, and answers with
 * what to tell it of the typed ones. Only Android's needs this: iOS drops an unfinished word by itself.
 */
export const useFreshKeyboard: (shown: string) => (heard: string) => void = () => ignore;
