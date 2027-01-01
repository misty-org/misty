import { useIsFocused } from "@react-navigation/native";
import { useEffect, useRef } from "react";
import { BackHandler } from "react-native";

/** What Android's Back does on this page before it leaves it, while `on`. An open sheet takes Back first. iOS has no such button. */
export function useBack(on: boolean, act: () => void) {
  const latest = useRef(act);
  useEffect(() => {
    latest.current = act;
  });
  const wanted = useIsFocused() && on;
  useEffect(() => {
    if (!wanted) return;
    const back = BackHandler.addEventListener("hardwareBackPress", () => {
      latest.current();
      return true;
    });
    return () => back.remove();
  }, [wanted]);
}
