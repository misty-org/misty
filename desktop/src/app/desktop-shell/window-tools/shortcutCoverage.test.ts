import { expect, it } from "vitest";
import { WINDOW_ACTIONS } from "@misty/agent-kit/tools/windowActionsGenerated";
import actions from "@misty/agent-kit/tools/actions_generated.json";
import { shortcutCommandRegistry } from "@shared/shortcuts/registry";

/**
 * What a shortcut does, an agent can do too, with the command beside it. A new one fails here until someone says which
 * command that is, or that only a person has a use for it.
 */
const PERSON = "only a person has a use for it";
const byShortcut: [pattern: RegExp, action: string][] = [
  [/^app\.open_settings$/, "app.navigate"],
  [/^account\./, PERSON],
  [/^(app\.open_(chat|files)|space\.(open_tasks|section_\d+))$/, "app.navigate"],
  [/^app\.switch_space$/, "app.switch_space"],
  [/^app\.(previous_mode|forceReload)$/, PERSON],
  [/^app\.zoom_(in|out|reset)$/, "app.settings_update"],
  [/^app\.command_palette$/, "app.search"],
  [/^tasks\.new$/, "teams.task_create"],
  [/^tasks\.new_team$/, "teams.create"],
  [/^browser\.(focus_address|find_in_page|hard_reload|grab_element|devtools)$/, PERSON],
  [/^browser\.history$/, "history.list"],
  [/^call\.(toggle_mic|toggle_camera|raise_hand|push_to_talk)$/, PERSON],
  [/^chat\.(search|dictate)$/, PERSON],
  [/^chat\.(activity|changes|browser|files|terminal|memory)$/, "toolkit.open"],
  [/^chat\.background_tasks$/, "background.list"],
  [/^rightPanel\.\w+$/, "toolkit.open"],
  [/^modelPicker\./, PERSON],
  [/^dashboard\.toggle$/, "chats.list"],
  [/^usage\./, "usage.get"],
  [/^files\.(open|up|back|forward|go_\w+|quick_look|info)$/, "files.list"],
  [/^files\.search$/, "files.search"],
  [/^files\.(copy|duplicate|copy_to_other|copy_path)$/, "files.copy"],
  [/^files\.(cut|paste|move_to_other)$/, "files.move"],
  [/^files\.rename$/, "files.rename"],
  [/^files\.new_folder$/, "files.create_folder"],
  [/^files\.trash$/, "files.trash"],
  [/^files\.delete_now$/, "files.delete"],
  [/^files\.reveal$/, "files.reveal"],
  [/^files\.tag_\d+$/, "files.tag"],
  [/^files\.(undo|redo|select_all|toggle_hidden|view_\w+|two_panes)$/, PERSON],
  [/^terminal\.\w+$/, "terminals.send"],
  [/^tab\.openQuickCommandsMenu$/, PERSON],
  [/^(tab\.closeAll|workspace\.(close_tab|clear_tabs))$/, "tabs.close"],
  [/^editor\.(toggleChangesView|openFavorite)$/, "toolkit.open"],
  [/^(themeEditor\.toggle|theme\.select|appearance\.cycle)$/, "app.settings_update"],
  [/^pullRequest\.copyNumber$/, "forge.pr_list"],
  [/^(settings|page)\.search$/, PERSON],
  [/^workspace\.(toggle_sidebar|toggle_dotfiles|focus(Next|Previous))$/, PERSON],
  [/^workspace\.(show_explorer|show_changes|show_simulator|open_markdown)$/, "toolkit.open"],
  [/^workspace\.show_checks$/, "forge.pr_checks"],
  [/^workspace\.show_commands$/, "app.search"],
  [/^workspace\.review_notes$/, "forge.pr_line_comment"],
  [/^workspace\.tab_\w+$/, "tabs.show"],
  [/^workspace\.new_markdown$/, "files.write"],
  [/^workspace\.search_files$/, "files.grep"],
  [/^workspace\.copy_(relative_)?path$/, "files.list"],
  [/^workspace\.choose_local_agent$/, "tabs.open"],
  [/^workspace\.recent_tab$/, "tabs.show"],
  [/^workspace\.move_tab_(left|right)$/, "tabs.move"],
  [/^workspace\.quick_open$/, "files.search"],
  [/^workspace\.new_window$/, "windows.open"],
  [/^workspace\.close_window$/, PERSON],
  [/^workspace\.swap_panel_next$/, "tabs.move"],
  [/^workspace\.new_tab$/, "tabs.open"],
  [/^workspace\.reopen_tab$/, "tabs.reopen"],
  [/^workspace\.(next_tab|previous_tab)$/, "tabs.show"],
  [/^workspace\.focus_pane_\w+$/, "panes.focus"],
  [/^workspace\.(split_(right|down)|arrange_panes)$/, "panes.split"],
  [/^workspace\.close_pane$/, "panes.close"],
  [/^navigation\.(back|forward|refresh)$/, PERSON],
];

const known = new Set<string>([
  ...WINDOW_ACTIONS,
  ...Object.values(actions as Record<string, unknown>)
    .flatMap((value) => (Array.isArray(value) ? value : []))
    .flatMap(({ domain, action }: { domain?: string; action?: string }) => `${domain}.${action}`),
]);

it("has a command for agents behind every shortcut", () => {
  const without = shortcutCommandRegistry
    .map(({ id }) => id)
    .filter((id) => !byShortcut.some(([pattern]) => pattern.test(id)));
  expect(without).toEqual([]);
});

it("names only commands there are", () => {
  const named = byShortcut.map(([, action]) => action).filter((action) => action !== PERSON);
  expect(named.filter((action) => !known.has(action))).toEqual([]);
});
