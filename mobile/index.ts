import "./global.css";
import { registerRootComponent } from "expo";
import "./src/model/randomValues";
import { App } from "./src/App";
import { answerFromNotices } from "./src/notices/answerNotice";

registerRootComponent(App);
// A notification can be answered while there is no window, so this can't wait for a page.
answerFromNotices();
