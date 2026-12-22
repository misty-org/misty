import { useThemeColor } from "@misty/ui-native";
import { DarkTheme, DefaultTheme, NavigationContainer } from "@react-navigation/native";
import { createNativeStackNavigator } from "@react-navigation/native-stack";
import { StatusBar } from "expo-status-bar";
import { useColorScheme } from "react-native";
import { GestureHandlerRootView } from "react-native-gesture-handler";
import { KeyboardProvider } from "react-native-keyboard-controller";
import { SafeAreaProvider, initialWindowMetrics } from "react-native-safe-area-context";
import { DevicesScreen } from "./settings/DevicesScreen";
import { SettingsScreen } from "./settings/SettingsScreen";
import type { Pages } from "./shell/pages";
import { Home } from "./shell/Home";
import { ConversationScreen } from "./work/ConversationScreen";

const Stack = createNativeStackNavigator<Pages>();

export function App() {
  const background = useThemeColor("charcoal-bg");
  const base = useColorScheme() === "light" ? DefaultTheme : DarkTheme;
  return (
    <GestureHandlerRootView style={{ flex: 1 }}>
      <SafeAreaProvider initialMetrics={initialWindowMetrics}>
        <KeyboardProvider>
          <NavigationContainer theme={{ ...base, colors: { ...base.colors, background } }}>
            <StatusBar style="auto" />
            <Stack.Navigator screenOptions={{ headerShown: false, fullScreenGestureEnabled: true }}>
              <Stack.Screen name="Home" component={Home} />
              <Stack.Screen name="Conversation" component={ConversationScreen} />
              <Stack.Screen name="Settings" component={SettingsScreen} />
              <Stack.Screen name="Devices" component={DevicesScreen} />
            </Stack.Navigator>
          </NavigationContainer>
        </KeyboardProvider>
      </SafeAreaProvider>
    </GestureHandlerRootView>
  );
}
