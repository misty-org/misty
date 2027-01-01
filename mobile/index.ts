import "./global.css";
import { registerRootComponent } from "expo";
import "./src/state/randomValues";
import { App } from "./src/App";
import { answerFromNotices } from "./src/features/settings/notices/answerNotice";

registerRootComponent(App);
// A notification can be answered while there is no window, so this can't wait for a page.
answerFromNotices();
