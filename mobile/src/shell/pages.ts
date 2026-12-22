import type { NativeStackNavigationProp } from "@react-navigation/native-stack";

/** The pages pushed over the app's tabs, and what each needs. */
export type Pages = {
  Home: undefined;
  Conversation: { id: string };
  Settings: undefined;
  Devices: undefined;
};

export type PagesNavigation = NativeStackNavigationProp<Pages>;
