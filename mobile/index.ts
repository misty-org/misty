import "./global.css";
import { registerRootComponent } from "expo";
import "./src/model/random_values";
import { App } from "./src/App";
import { answerFromNotices } from "./src/notices/answer_notice";

registerRootComponent(App);
// A notification can be answered while there is no window, so this can't wait for a page.
answerFromNotices();
