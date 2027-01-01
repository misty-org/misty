# Misty for iPhone and Android

The phone app, in React Native with Expo. It needs Rust and `misty-ui` beside the `misty` folder.

- For iOS: Xcode 26, CocoaPods, and Rust's `aarch64-apple-ios` and `aarch64-apple-ios-sim` targets.
- For Android: JDK 17, Rust's `aarch64-linux-android` target, and Google's SDK in `ANDROID_HOME` with
  platform 37.0, build tools 37.0.0 and NDK 27.1.12297006. The build script runs on a Mac.

```sh
npm install
npm run engines
node modules/session/engine/build.mjs
npm run boards
npm run code
npm run terminal
npm run licenses
npm run ios
```

On Android the engines are built with `npm run engines -- --android`, and `npm run android` runs the app.

`npm run engines` builds the Docs, Sheets and Slides engines. Run it once, and again after changing
anything in `desktop/src-tauri/crates/misty-office` or the engines under it.

`node modules/session/engine/build.mjs` builds the sign-in engine, from `mobile/modules/session/engine/crate`. Run it once,
and again after changing anything there.

`npm run boards` builds the page and whiteboard editors into `assets/boards`, from `mobile/web/boards`.
`npm run code` does the same for the page that shows a workspace's files, into `assets/code`, from `mobile/web/code`,
and `npm run terminal` for the terminal's screen, into `assets/terminal`, from `mobile/web/terminal`.
They use the desktop app's own editors, so run `npm install` in the `misty` folder first, and run them
again after changing any of them. No build is committed.

`npm run licenses` writes the third-party notices into `assets/licenses.json.txt`. Run it again after packages change.

`npm run ios` generates `ios/`, builds the app and opens it in the simulator, and `npm run android` does
the same with `android/` and an emulator. Neither folder is ever committed: change `app.json` instead, or
`plugins/android.js` for what it has no setting for. The Android app is for 64-bit ARM alone. After that,
`npm start` is enough unless a native package changes.

**Everything in the app is real.** It signs in to a Misty server, and conversations, chats, tasks, the Library and calls
come from that server and from the owner's own computers. There is no sample data.

A development build signs in to the development Misty Cloud. To use a server on this computer, choose
"Use another server" on the welcome page and enter its address, such as `localhost:8081`. An Android
emulator reaches this computer after `adb reverse tcp:8081 tcp:8081`.

- `src/shell`: the five tabs (Build, Inbox, Social, Search and Profile) and the bars around them, and `Beside`, which puts the open page beside them on an iPad
- `src/inbox`: what waits for the person from every Space, answered where it stands
- `src/profile`: the person's own page, and the way to the Hub and Settings
- `src/work`: the Build page, conversations, approvals and starting new work. A conversation is kept in the server's
  own format, and `packages/work` reads it for both apps: `src/model/turnReading.ts` only joins them.
  `src/work/composer` is the message box. What an agent offers comes from the computer that runs it,
  and `src/model/agentStore.ts` keeps it, so it can still be picked while that computer sleeps
- `src/chats`: Spaces, channels, direct messages and threads
- `src/tasks`: task lists, the task page and adding a task
- `src/repository`: diffs, pull requests, issues and reviews
- `src/workspaces`: a computer's workspaces, scripts and worktrees, and a workspace's files: their list, a small
  editor and what to do when a file changed on the computer. `projects.ts` asks a computer about a project
- `src/spaces`, `src/teams`: a Space's people, roles, channels and invitations, and its teams with their labels and fields
- `src/shared`: shared workspaces, and Build chats someone shared to read
- `src/swarms`: several chats that work on one thing together, and what each reported
- `src/automations`: what starts a workflow, its runs, and the questions it waits on
- `src/permissions`: what agents may do on each page
- `src/usage`: what is left of each agent's plan
- `src/search`: finds anything in Misty
- `src/bots`, `src/calendar`, `src/hub`: the pages of the same names on the desktop. `src/extensions` is part of the Hub
- `src/notices`: notifications, and the notices inside the app
- `src/model`: the stores. `live.ts` keeps them up to date and catches up after the phone sleeps
- `src/library`: a Space's files, and what shows each kind. `src/library/edit` holds the editing tools
- `modules/office`: the bridge to the engines, which also draws PDF pages. It decides nothing: what a
  request means is in `desktop/src-tauri/crates/misty-office`, which the desktop app edits files with too
- `modules/session`: the bridge to the sign-in engine in `mobile/modules/session/engine/crate`. The engine makes the key in the
  Secure Enclave, keeps the tokens in the keychain and sends every request to the server, so no token
  reaches JavaScript. The bridge also asks iOS about notifications
- `src/tests`: what stands in for the phone in tests, which `npm test` runs
- `src/onboarding`: the welcome, signing in, and setting up a new account
- `src/account`: what the two share, such as the password rules
- `mobile/web/boards`: the page and whiteboard editors, shown in a web view, as are `mobile/web/code`
  and `mobile/web/terminal`. None of them can leave the app or use the network. The only other web views show
  a page an agent drew (`src/work/Turn.tsx`) and WebM videos (`src/library/WebmViewer.tsx`)
- `src/terminal`: a shell on one of the owner's computers. The phone has no shell of its own: it draws what
  the computer sends and sends what is typed, over Misty's signed connection
- `src/calls`: voice channels and the call. `live_engine.tsx` carries a real one with LiveKit, and
  `packages/work/src/calls` decides everything about it, as on the desktop.
  The simulator has no camera, and a Mac may not lend it a microphone, so check those on a phone
- `src/settings`: the profile, security, computers and the app's own settings
- Components come from `misty-ui/mobile`. Add a missing one there, not here.

Code for one platform goes in its own file beside the shared one: `Name.android.tsx` beside `Name.tsx`.
Use one only where the phones truly differ. Those are the views that zoom and scroll both ways, the keyboard's helpers and a call's speaker choice.
