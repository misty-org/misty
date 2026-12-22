import "@/styles/styles.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import ReactDOM from "react-dom/client";
import { CompanionCursor, type CompanionMood } from "@misty/ui";
import { applyCachedAppTheme } from "@/features/settings";

document.documentElement.dataset.view = "cursor";
document.documentElement.removeAttribute("data-misty-booting");
applyCachedAppTheme();

interface CompanionStateEvent {
  mood: CompanionMood;
  caption?: string | null;
}

function CursorApp() {
  const [state, setState] = useState<CompanionStateEvent>({
    mood: "working",
    caption: null,
  });

  useEffect(() => {
    let active = true;
    void invoke<CompanionStateEvent>("computer_use_cursor_state")
      .then((initial) => {
        if (active && initial) setState(initial);
      })
      .catch(() => undefined);
    const unlisten = listen<CompanionStateEvent>("misty://companion-state", (event) => {
      if (active && event.payload) {
        setState(event.payload);
      }
    });
    return () => {
      active = false;
      void unlisten.then((stop) => stop()).catch(() => undefined);
    };
  }, []);

  return <CompanionCursor mood={state.mood} caption={state.caption} />;
}

const root = document.getElementById("root");
if (root) {
  ReactDOM.createRoot(root).render(<CursorApp />);
}
