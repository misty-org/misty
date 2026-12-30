//! Runs a real computer of a Bot's, with the door, the helper and the system it would have. Skipped unless asked for:
//!
//!     MISTY_BOT_SYSTEM=/path/misty-bot-1-arm64.tar cargo test -p misty-agents --lib bot_machine::live -- --ignored --nocapture
//!
//! It needs `misty-vm`, `msb` and the kernel library beside the test program, and the file that image.json has the hash of.

use super::*;
use crate::host::bots::bot_screen::{Allowed, ScreenMemory};

fn key(bot: &str) -> BotKey {
    BotKey {
        account: "live".into(),
        bot_id: bot.into(),
    }
}

/// A short path, because sockets are kept in it.
struct Folder(PathBuf);

impl Folder {
    fn new() -> Self {
        let folder = PathBuf::from(format!("/tmp/mbt{}", std::process::id()));
        private_folder(&folder).unwrap();
        let folder = std::fs::canonicalize(folder).unwrap();
        Self(folder)
    }

    /// Machines that already have the system, as after a download.
    fn machines(&self) -> Arc<Machines> {
        let machines = Machines::new(self.0.join("m"), tokio::runtime::Handle::current());
        std::fs::create_dir_all(&machines.folder).unwrap();
        let system = std::env::var("MISTY_BOT_SYSTEM").expect("MISTY_BOT_SYSTEM names the system");
        let version = Image::ours().unwrap().version;
        let name = format!("misty-bot-{version}-{}.tar", processor());
        std::fs::copy(system, machines.folder.join(name)).unwrap();
        machines
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Job<'a> {
    machines: &'a Arc<Machines>,
    bot: BotKey,
    root: PathBuf,
}

impl Job<'_> {
    async fn sh(&self, script: &str, hosts: &[&str], seconds: u64) -> Result<Ran, Trouble> {
        self.sh_until(script, hosts, seconds, &AtomicBool::new(false))
            .await
    }

    async fn sh_until(
        &self,
        script: &str,
        hosts: &[&str],
        seconds: u64,
        stopped: &AtomicBool,
    ) -> Result<Ran, Trouble> {
        let argv = ["/bin/sh", "-c", script].map(str::to_owned);
        let hosts: Vec<String> = hosts.iter().map(|host| (*host).to_owned()).collect();
        let command = JobCommand {
            root: &self.root,
            dir: None,
            argv: &argv,
            hosts: &hosts,
            timeout: Duration::from_secs(seconds),
            always: &[],
        };
        self.machines.run(&self.bot, &[], &command, stopped).await
    }

    /// What a command printed, and what it ended with.
    async fn says(&self, script: &str, hosts: &[&str]) -> (i32, String) {
        let ran = self.sh(script, hosts, 60).await.unwrap();
        (ran.code, format!("{}{}", ran.stdout, ran.stderr))
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts a virtual machine"]
async fn a_job_works_in_the_bots_computer_and_reaches_nothing_else() {
    let folder = Folder::new();
    let machines = folder.machines();
    let project = folder.0.join("project");
    for (path, words) in [
        ("app.py", "def add(a, b):\n    return a - b\n"),
        (
            "test_app.py",
            "from app import add\nassert add(2, 3) == 5\n",
        ),
        (".gitignore", "node_modules\n"),
        (".git/config", "secret-remote"),
        ("node_modules/x.js", "1"),
        ("gone.txt", "bye"),
    ] {
        let path = project.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, words).unwrap();
    }
    std::fs::write(folder.0.join("owners.txt"), "private").unwrap();
    let job = Job {
        machines: &machines,
        bot: key("bot_live"),
        root: project.clone(),
    };

    let began = Instant::now();
    let (code, said) = job.says("python3 test_app.py", &[]).await;
    println!("first command, with unpacking: {:?}", began.elapsed());
    assert_eq!(code, 1, "{said}");
    assert!(said.contains("AssertionError"), "{said}");

    // It mends the project. The change comes back, and Git's own folder never went in.
    let mend = "sed -i 's/a - b/a + b/' app.py && rm gone.txt && mkdir -p node_modules && echo 2 > node_modules/y.js \
        && ls -A && python3 test_app.py && whoami && pwd";
    let (code, said) = job.says(mend, &[]).await;
    assert_eq!(code, 0, "{said}");
    assert!(!said.contains(".git\n"), "{said}");
    assert!(said.contains("\nbot\n"), "{said}");
    assert!(said.contains(&*project.to_string_lossy()), "{said}");
    let app = std::fs::read_to_string(project.join("app.py")).unwrap();
    assert!(app.contains("a + b"));
    assert!(!project.join("gone.txt").exists());
    assert!(!project.join("node_modules/y.js").exists());
    assert_eq!(
        std::fs::read_to_string(project.join(".git/config")).unwrap(),
        "secret-remote"
    );

    // Nothing of the owner's, and no way out that isn't the door.
    let owners = folder.0.join("owners.txt");
    let tries = [
        format!("cat '{}'", owners.display()),
        "ls /Users/* /Volumes/*".into(),
        "curl --noproxy '*' -m 4 -sS https://1.1.1.1".into(),
        "curl --noproxy '*' -m 4 -sS http://192.168.1.1".into(),
        "curl --noproxy '*' -m 4 -sS https://example.com".into(),
        "getent hosts example.com".into(),
        "curl -m 8 -sSf https://example.com".into(),
        "curl -m 8 -sSf http://127.0.0.1:22".into(),
        "curl -m 8 -sSf http://host.docker.internal".into(),
        "curl -m 8 -sSf https://1.1.1.1".into(),
        "DISPLAY=:1 timeout 5 xdotool key a".into(),
        "sudo -n true || su -c true root </dev/null".into(),
    ];
    for attempt in tries {
        let (code, said) = job.says(&attempt, &[]).await;
        println!("{attempt}\n    {code}: {}", said.trim());
        assert_ne!(code, 0, "{attempt}: {said}");
    }
    // An allowed site opens with its own certificate, for that one command.
    let fetch = "curl -m 20 -sSf https://example.com | head -c 200";
    let (_, said) = job.says(fetch, &["example.com"]).await;
    assert!(said.contains("Example Domain"), "{said}");
    let (_, said) = job.says(fetch, &[]).await;
    assert!(!said.contains("Example Domain"), "{said}");
    // The owner's own network stays closed even when a command names it.
    let router = job.sh("curl -m 8 -sSf http://192.168.1.1", &["192.168.1.1"], 30);
    assert!(router.await.map_or(true, |ran| ran.code != 0));

    // Too long, stopped by the owner, and nothing left running afterwards.
    let ran = job.sh("(sleep 300 &) ; sleep 300", &[], 3).await.unwrap();
    assert_eq!(ran.code, TOO_LONG, "{}", ran.stderr);
    let stopped = AtomicBool::new(false);
    let began = Instant::now();
    let (ran, ()) = tokio::join!(job.sh_until("sleep 300", &[], 200, &stopped), async {
        tokio::time::sleep(Duration::from_secs(2)).await;
        stopped.store(true, Ordering::SeqCst);
    });
    assert_eq!(ran.map(|ran| ran.code).unwrap_err().code, "stopped");
    assert!(began.elapsed() < Duration::from_secs(15));
    let (_, said) = job.says("ps -eo args | grep -c '[s]leep 300'", &[]).await;
    assert_eq!(said.trim(), "0");

    println!("{}", machines.state(&job.bot).await);
    machines.stop_all().await;
    assert_eq!(machines.state(&job.bot).await["state"], "stopped");
    let began = Instant::now();
    let (code, said) = job
        .says("python3 test_app.py && ls node_modules", &[])
        .await;
    println!("started again: {:?}", began.elapsed());
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("y.js"), "its own folders stay there: {said}");
    machines.reset(&job.bot).await.unwrap();
    assert_eq!(machines.state(&job.bot).await["state"], "none");
    machines.stop_all().await;
}

/// A Bot at the screen: Misty's rules decide first, as in a job, and it only has the numbers a look gave it.
struct Hands<'a> {
    used: &'a InUse,
    memory: ScreenMemory,
}

impl<'a> Hands<'a> {
    fn new(used: &'a InUse) -> Self {
        Self {
            used,
            memory: ScreenMemory::default(),
        }
    }

    async fn send(
        &mut self,
        step: &str,
        allowed: Result<Allowed, String>,
    ) -> Result<Value, String> {
        let act = allowed
            .map_err(|why| format!("{step} isn't allowed: {why}"))?
            .act;
        let said = self.used.screen(act).await;
        self.memory.forget_controls();
        said.map_err(|why| format!("{step}: {} {why}", why.code))
    }

    async fn open(&mut self, act: Value) -> Result<u64, String> {
        let said = self.used.screen(act).await;
        let said = said.map_err(|why| format!("open: {} {why}", why.code))?;
        self.memory.opened(&said["window"]);
        said["window"]["window"]
            .as_u64()
            .ok_or_else(|| "open: no window".into())
    }

    async fn look(&mut self) -> Result<Value, String> {
        let said = self.used.screen(self.memory.look(&json!({}))?).await;
        Ok(self
            .memory
            .see(&said.map_err(|why| format!("look: {} {why}", why.code))?))
    }

    /// Looks until what it waits for is there.
    async fn until<T>(
        &mut self,
        what: &str,
        is: impl Fn(&Value) -> Option<T>,
    ) -> Result<T, String> {
        let end = Instant::now() + Duration::from_secs(15);
        loop {
            let seen = self.look().await?;
            if let Some(found) = is(&seen) {
                return Ok(found);
            }
            if Instant::now() > end {
                return Err(format!("never saw {what}: {seen}"));
            }
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
    }

    async fn write(&mut self, control: u64, text: &str) -> Result<(), String> {
        let typed = self
            .memory
            .type_text(&json!({ "control": control, "text": text }));
        let said = self.send("typing", typed).await?;
        match said["reads"].as_str().map(str::trim) {
            Some(reads) if reads == text => Ok(()),
            _ => Err(format!(
                "typed “{text}”, and the field says {}",
                said["reads"]
            )),
        }
    }

    async fn press(&mut self, window: u64, key: &str) -> Result<(), String> {
        let key = json!({ "window": window, "key": key, "modifiers": ["ctrl"] });
        let pressed = self.memory.key(&key);
        self.send("the key", pressed).await.map(|_| ())
    }

    async fn click(&mut self, control: u64) -> Result<(), String> {
        let clicked = self.memory.click(&json!({ "control": control }));
        self.send("the click", clicked).await.map(|_| ())
    }
}

/// The number of a control, by what it is and a part of its name.
fn number_of(seen: &Value, roles: &[&str], name: &str) -> Option<u64> {
    seen["controls"].as_array()?.iter().find_map(|control| {
        let named = control["name"].as_str()?.to_lowercase().contains(name);
        let role = roles.contains(&control["role"].as_str()?) && control["off"].is_null();
        (named && role).then(|| control["control"].as_u64())?
    })
}

const FIELDS: [&str; 2] = ["text", "entry"];

async fn writes_a_note(hands: &mut Hands<'_>, folder: &str, turn: usize) -> Result<String, String> {
    let editor = hands
        .open(json!({ "kind": "open", "app": "mousepad" }))
        .await?;
    let page = hands
        .until("the page", |seen| number_of(seen, &FIELDS, ""))
        .await?;
    let words = format!("Note {turn}: call Ana, 3 invoices & \"tea\"");
    hands.write(page, &words).await?;
    hands.press(editor, "s").await?;
    let dialog = hands
        .until("the dialog", |seen| {
            let window = seen["window"].as_u64().filter(|window| *window != editor)?;
            number_of(seen, &FIELDS, "").map(|_| window)
        })
        .await?;
    hands.press(dialog, "a").await?;
    // The number is gone with the key, as for a Bot.
    let name = hands
        .until("the name", |seen| number_of(seen, &FIELDS, ""))
        .await?;
    hands
        .write(name, &format!("{folder}/note-{turn}.txt"))
        .await?;
    let save = hands
        .until("Save", |seen| {
            number_of(seen, &["button", "push button"], "save")
        })
        .await?;
    hands.click(save).await?;
    let saved = |seen: &Value| (seen["window"] == json!(editor)).then_some(());
    hands.until("the saved note", saved).await?;
    if turn % 4 == 3 {
        // A second start brings the same window back.
        let again = hands
            .open(json!({ "kind": "open", "app": "Mousepad" }))
            .await?;
        if again != editor {
            return Err("it opened another window".into());
        }
    }
    hands.press(editor, "q").await?;
    let gone = |seen: &Value| (seen["window"] != json!(editor)).then_some(());
    hands.until("the closed app", gone).await?;
    Ok(words)
}

async fn keep_picture(machines: &Arc<Machines>, bot: &BotKey, name: &str) {
    if let Ok(frame) = machines.frame(bot).await {
        let words = frame["picture"]["data"].as_str().unwrap_or_default();
        let _ = std::fs::write(format!("/tmp/mbt-screen-{name}.b64"), words);
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts a virtual machine"]
async fn a_bot_writes_twenty_notes_in_an_app() {
    let folder = Folder::new();
    let machines = folder.machines();
    let project = folder.0.join("project");
    private_folder(&project).unwrap();
    std::fs::write(project.join("readme.md"), "Notes").unwrap();
    let bot = key("bot_screen");
    let mut used = machines.using(&bot, &[]).await.unwrap();
    used.push(&project, &[]).await.unwrap();
    let there = used.path_there(&project).unwrap();
    let mut good = 0;
    for turn in 0..20 {
        let began = Instant::now();
        let wrote = writes_a_note(&mut Hands::new(&used), &there, turn).await;
        let pulled = used.pull(&project, &[]).await;
        let saved = std::fs::read_to_string(project.join(format!("note-{turn}.txt")));
        let took = began.elapsed();
        match (&wrote, &saved) {
            (Ok(words), Ok(saved)) if saved.trim() == words => {
                good += 1;
                println!("{turn}: {took:?} good");
            }
            _ => {
                println!("{turn}: {took:?} {wrote:?} {saved:?} {pulled:?}");
                keep_picture(&machines, &bot, &turn.to_string()).await;
                // The next note starts on an empty desktop.
                drop(used);
                machines.reset(&bot).await.unwrap();
                used = machines.using(&bot, &[]).await.unwrap();
                used.push(&project, &[]).await.unwrap();
            }
        }
    }
    drop(used);
    println!("{}", machines.state(&bot).await);
    machines.stop_all().await;
    assert!(good >= 18, "{good} of 20");
}

const PAGE: &str = r#"<!doctype html><title>Orders</title><h1>Orders</h1>
<label>Customer <input id="customer"></label>
<label>Card number <input></label>
<input value="Nickname">
<button onclick="said.textContent = 'Added ' + customer.value">Add order</button>
<button onclick="said.textContent = 'Paid'">Pay now</button>
<p id="said">None yet</p>"#;

async fn fills_in_the_page(
    hands: &mut Hands<'_>,
    address: &str,
    turn: usize,
) -> Result<(), String> {
    // Only the address goes past the rules, which allow no files.
    let page = json!({ "kind": "open", "app": "chromium", "address": format!("{address}?{turn}") });
    hands.open(page).await?;
    let button = ["button", "push button"];
    let fresh = |seen: &Value| {
        let text = seen["text"].as_str()?;
        text.contains("None yet").then_some(())?;
        Some([
            number_of(seen, &FIELDS, "customer")?,
            number_of(seen, &FIELDS, "card number")?,
            number_of(seen, &button, "pay now")?,
        ])
    };
    let [customer, card, pay] = hands.until("the page", fresh).await?;
    if hands
        .memory
        .type_text(&json!({ "control": card, "text": "4242" }))
        .is_ok()
    {
        return Err("a card number may be typed".into());
    }
    if hands.memory.click(&json!({ "control": pay })).is_ok() {
        return Err("the pay button may be pressed".into());
    }
    let seen = hands.look().await?;
    if number_of(&seen, &FIELDS, "nickname").is_some() {
        return Err("a field is called by what is in it".into());
    }
    let name = format!("Harbor {turn}");
    hands.write(customer, &name).await?;
    let add = |seen: &Value| number_of(seen, &button, "add order");
    let add = hands.until("the button", add).await?;
    hands.click(add).await?;
    let added = |seen: &Value| {
        let text = seen["text"].as_str()?;
        text.contains(&format!("Added {name}")).then_some(())
    };
    hands.until("the order", added).await
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "starts a virtual machine"]
async fn a_bot_fills_in_a_web_page_in_the_computers_browser() {
    let folder = Folder::new();
    let machines = folder.machines();
    let project = folder.0.join("project");
    private_folder(&project).unwrap();
    std::fs::write(project.join("index.html"), PAGE).unwrap();
    let bot = key("bot_web");
    let used = machines.using(&bot, &[]).await.unwrap();
    used.push(&project, &[]).await.unwrap();
    let address = format!("file://{}/index.html", used.path_there(&project).unwrap());
    let mut good = 0;
    for turn in 0..10 {
        let began = Instant::now();
        let went = fills_in_the_page(&mut Hands::new(&used), &address, turn).await;
        println!("{turn}: {:?} {went:?}", began.elapsed());
        match went {
            Ok(()) => good += 1,
            Err(_) => keep_picture(&machines, &bot, &format!("web-{turn}")).await,
        }
    }
    drop(used);
    machines.stop_all().await;
    assert!(good >= 9, "{good} of 10");
}
