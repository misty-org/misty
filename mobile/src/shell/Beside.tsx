import { FirstInPane, Pane } from "@misty/ui-native";
import { CommonActions, NavigationContext, type NavigationHelpers, type ParamListBase, type StackNavigationState } from "@react-navigation/native";
import type { NativeStackNavigationOptions } from "@react-navigation/native-stack";
import { useContext, useMemo, type ComponentProps, type ReactNode } from "react";
import { useWindowDimensions, View } from "react-native";
import { useTaskView } from "@/model/task_store";
import { HomeLists } from "./Home";
import { useHomeTab } from "./home_tab";
import { Opened, useBeside } from "./opened";
import type { Pages, PagesNavigation } from "./pages";

/** Pages that take the whole window, over the list too. */
const whole = new Set<string>(["Call", "Editor"] satisfies (keyof Pages)[]);

type State = StackNavigationState<ParamListBase>;

/** The page beside the list: the first one after Home, whatever was opened from it since. */
const firstOf = (state: State) => {
  const route = state.routes[1];
  return route && !whole.has(route.name) ? route : undefined;
};

const alike = (one: object | undefined, other: object | undefined) => JSON.stringify(one ?? {}) === JSON.stringify(other ?? {});

/** The list's way around: what it opens takes the place of what was open beside it, instead of covering it. */
function useListNavigation(navigation: NavigationHelpers<ParamListBase>) {
  return useMemo(() => {
    const open = (name: string, params?: object) => {
      const state = navigation.getState() as State;
      const [home, first] = state.routes;
      if (!home || name === "Home" || whole.has(name)) return navigation.navigate(name, params);
      const same = first?.name === name && alike(first.params, params);
      if (same && state.routes.length === 2) return;
      const next = same ? first : { key: `${name}-${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`, name, params };
      navigation.dispatch(CommonActions.reset({ ...state, index: 1, routes: [home, next] }));
    };
    // The list is always in view, so it never gains or loses focus.
    return { ...navigation, navigate: open, push: open, isFocused: () => true, addListener: () => () => undefined } as unknown as PagesNavigation;
  }, [navigation]);
}

/** Around every page. On an iPad the tabs stay in a column at the start, with the open page beside them. */
export function PagesBeside({ state, navigation, children }: { state: State; navigation: NavigationHelpers<ParamListBase>; children: ReactNode }) {
  const { width } = useWindowDimensions();
  const wide = useBeside();
  const list = useListNavigation(navigation);
  const [home] = state.routes;
  const beside = wide && home?.name === "Home";
  const first = beside ? firstOf(state) : undefined;
  const covered = whole.has(state.routes[state.index]?.name ?? "");
  // A board and a calendar of tasks need more than a column, so they have the window until a task is opened.
  const layout = useTaskView().display.layout;
  const fills = useHomeTab(({ tab }) => tab === "tasks") && layout !== "list";
  const column = width >= 1100 ? 360 : 320;
  const alone = fills && state.routes.length === 1;
  const opened = useMemo(() => ({ first, fills }), [fills, first]);
  return (
    <Opened.Provider value={opened}>
      <View className="flex-1 flex-row bg-charcoal-bg">
        {beside ? (
          <View
            style={[{ width: alone ? width : column, display: covered ? "none" : "flex" }, alone && { position: "absolute", top: 0, bottom: 0, left: 0, zIndex: 1 }]}
            className="border-r-[0.5px] border-charcoal-border bg-charcoal-bg"
          >
            <Pane width={alone ? width : column}>
              <NavigationContext.Provider value={list as unknown as ComponentProps<typeof NavigationContext.Provider>["value"]}>
                <HomeLists params={home.params} />
              </NavigationContext.Provider>
            </Pane>
          </View>
        ) : null}
        <View className="min-w-0 flex-1">
          <Pane width={beside && !covered && !alone ? width - column : width}>{children}</Pane>
        </View>
      </View>
    </Opened.Provider>
  );
}

/** Around each page, so the first one beside the list has no Back to nowhere. */
export function PageBeside({ route, navigation, children }: { route: { key: string }; navigation: { goBack: () => void }; children: ReactNode }) {
  const { first, fills } = useContext(Opened);
  return (
    <FirstInPane first={first?.key === route.key} leave={navigation.goBack} closes={fills}>
      {children}
    </FirstInPane>
  );
}

/** The page beside the list changes at once, and a swipe doesn't take it away. What it opens slides over it as on a phone. */
export const besideOptions = (beside: boolean, route: { key: string }, navigation: { getState: () => unknown }): NativeStackNavigationOptions =>
  beside && firstOf(navigation.getState() as State)?.key === route.key
    ? { animation: "none", gestureEnabled: false, fullScreenGestureEnabled: false }
    : { fullScreenGestureEnabled: true };
