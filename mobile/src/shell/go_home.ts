import { StackActions, type NavigationAction } from "@react-navigation/native";
import { openTab, type Tab } from "./home_tab";

/** Goes back to the tabs, to one of them when it is named. What draws no page has only `dispatch` of navigation. */
export function goHome(navigation: { dispatch: (action: NavigationAction) => void }, tab?: Tab) {
  if (tab) openTab(tab);
  navigation.dispatch(StackActions.popTo("Home"));
}
