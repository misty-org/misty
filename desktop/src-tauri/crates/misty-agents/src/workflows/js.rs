//! Runs JavaScript in a runtime of its own on its own thread. It has no files, no network and no timers: whatever it
//! wants from outside it asks for by message, and what answers decides whether it gets it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use base64::Engine as _;
use hmac::{Hmac, Mac};
use rquickjs::function::{Func, Opt};
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{
    CatchResultExt, Context, Ctx, Function, Module, Object, Runtime, TypedArray, Value,
};
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

const STACK: usize = 8 * 1024 * 1024;
const SCRIPT_STACK: usize = 2 * 1024 * 1024;
/// How long it may go on without waiting for anything.
const SLICE: Duration = Duration::from_secs(20);

/// Something the script asks for. `id` is 0 when it only tells.
#[derive(Debug)]
pub(crate) struct Call {
    pub kind: String,
    pub id: u32,
    pub body: String,
}

enum Message {
    Deliver(u32, Result<String, String>),
    Cancel,
    Stop,
}

pub(crate) struct Script {
    messages: Sender<Message>,
    stopped: Arc<AtomicBool>,
}

#[derive(Clone)]
pub(crate) struct Answers(Sender<Message>);

impl Answers {
    pub(crate) fn deliver(&self, id: u32, answer: Result<String, String>) {
        let _ = self.0.send(Message::Deliver(id, answer));
    }
}

pub(crate) struct Limits {
    pub memory: usize,
    /// How long all of it may take, waiting included.
    pub time: Option<Duration>,
    pub services: bool,
}

struct Services;

impl Resolver for Services {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        let found = match name.strip_prefix("service:") {
            Some(service) => service.to_owned(),
            None => {
                let file = name
                    .rsplit('/')
                    .next()
                    .unwrap_or(name)
                    .trim_end_matches(".js");
                format!("shared/{file}")
            }
        };
        if crate::workflows::pack::module(&found).is_some() {
            Ok(found)
        } else {
            Err(rquickjs::Error::new_resolving(base, name))
        }
    }
}

impl Loader for Services {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js>> {
        let source = crate::workflows::pack::module(name)
            .ok_or_else(|| rquickjs::Error::new_loading(name))?;
        Module::declare(ctx.clone(), name, source)
    }
}

impl Script {
    /// Starts `source` and hands it `input`. It ends when it tells `end`, when it is stopped or when it breaks, which
    /// comes as a last `broken` call.
    pub(crate) fn start(
        source: &'static str,
        input: String,
        limits: Limits,
    ) -> Result<(Self, Answers, UnboundedReceiver<Call>), String> {
        let (messages, inbox) = channel();
        let (calls, outbox) = unbounded_channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        std::thread::Builder::new()
            .name("workflow".into())
            .stack_size(STACK)
            .spawn(move || {
                let ended = calls.clone();
                if let Err(problem) = work(source, &input, &limits, &stop, &calls, &inbox) {
                    let _ = ended.send(Call {
                        kind: "broken".into(),
                        id: 0,
                        body: problem,
                    });
                }
            })
            .map_err(|error| error.to_string())?;
        let answers = Answers(messages.clone());
        Ok((Self { messages, stopped }, answers, outbox))
    }

    pub(crate) fn cancel(&self) {
        let _ = self.messages.send(Message::Cancel);
    }
}

impl Drop for Script {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
        let _ = self.messages.send(Message::Stop);
    }
}

fn work(
    source: &str,
    input: &str,
    limits: &Limits,
    stop: &Arc<AtomicBool>,
    calls: &UnboundedSender<Call>,
    inbox: &std::sync::mpsc::Receiver<Message>,
) -> Result<(), String> {
    let text = |error: rquickjs::Error| error.to_string();
    let runtime = Runtime::new().map_err(text)?;
    runtime.set_memory_limit(limits.memory);
    runtime.set_max_stack_size(SCRIPT_STACK);
    let last = limits.time.map(|time| Instant::now() + time);
    let slice = Arc::new(Mutex::new(Instant::now() + SLICE));
    {
        let stop = stop.clone();
        let slice = slice.clone();
        runtime.set_interrupt_handler(Some(Box::new(move || {
            let now = Instant::now();
            stop.load(Ordering::Relaxed)
                || last.is_some_and(|last| now > last)
                || slice.lock().map_or(true, |slice| now > *slice)
        })));
    }
    if limits.services {
        runtime.set_loader(Services, Services);
    }
    let context = Context::full(&runtime).map_err(text)?;
    let state = Arc::new(State::default());
    let too_long = || {
        limits.time.map_or_else(
            || "It ran for too long without a pause.".to_owned(),
            |time| format!("It took longer than {} seconds.", time.as_secs()),
        )
    };
    let broke = |problem: String| {
        let out_of_time = last.is_some_and(|last| Instant::now() > last)
            || slice.lock().is_ok_and(|slice| Instant::now() > *slice);
        if out_of_time {
            too_long()
        } else {
            problem
        }
    };

    let in_time = || {
        let late = slice.lock().is_ok_and(|slice| Instant::now() > *slice)
            || last.is_some_and(|last| Instant::now() > last);
        if late {
            Err(too_long())
        } else {
            Ok(())
        }
    };

    context
        .with(|ctx| -> Result<(), String> {
            let put = natives(&ctx, calls.clone(), state.clone());
            put.catch(&ctx).map_err(|error| error.to_string())?;
            ctx.eval::<(), _>(source)
                .catch(&ctx)
                .map_err(|error| error.to_string())?;
            let start: Function = ctx.globals().get("__start").map_err(text)?;
            start
                .call::<_, ()>((input,))
                .catch(&ctx)
                .map_err(|error| error.to_string())
        })
        .map_err(broke)?;

    loop {
        if let Ok(mut slice) = slice.lock() {
            *slice = Instant::now() + SLICE;
        }
        // A job that is stopped for going on too long only counts as one that failed, so the clock is asked too.
        while context.with(|ctx| ctx.drain_jobs().is_err()) {
            in_time()?;
            if stop.load(Ordering::Relaxed) {
                return Ok(());
            }
        }
        if !state.ended.load(Ordering::Relaxed) {
            in_time()?;
        }
        if state.ended.load(Ordering::Relaxed) {
            return Ok(());
        }
        if state.open.load(Ordering::Relaxed) == 0 {
            return Err("It waits for something that never comes.".into());
        }
        let wait = last.map_or(Duration::from_secs(3600), |last| {
            last.saturating_duration_since(Instant::now())
        });
        let message = match inbox.recv_timeout(wait) {
            Ok(message) => message,
            Err(RecvTimeoutError::Timeout) if last.is_some() => return Err(too_long()),
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        context
            .with(|ctx| -> rquickjs::Result<()> {
                match message {
                    Message::Deliver(id, answer) => {
                        state.open.fetch_sub(1, Ordering::Relaxed);
                        let deliver: Function = ctx.globals().get("__deliver")?;
                        match answer {
                            Ok(body) => deliver.call((id, true, body)),
                            Err(problem) => deliver.call((id, false, problem)),
                        }
                    }
                    Message::Cancel => {
                        let cancel: Function = ctx.globals().get("__cancel")?;
                        cancel.call(())
                    }
                    Message::Stop => {
                        state.ended.store(true, Ordering::Relaxed);
                        Ok(())
                    }
                }
            })
            .map_err(|error| broke(error.to_string()))?;
        if state.ended.load(Ordering::Relaxed) {
            return Ok(());
        }
    }
}

#[derive(Default)]
struct State {
    ended: AtomicBool,
    /// How many answers it still waits for.
    open: std::sync::atomic::AtomicUsize,
}

fn natives(ctx: &Ctx<'_>, calls: UnboundedSender<Call>, state: Arc<State>) -> rquickjs::Result<()> {
    let native = Object::new(ctx.clone())?;
    native.set(
        "send",
        Func::from(move |kind: String, id: u32, body: String| {
            if state.ended.load(Ordering::Relaxed) {
                return;
            }
            if kind == "end" {
                state.ended.store(true, Ordering::Relaxed);
            }
            if id != 0 {
                state.open.fetch_add(1, Ordering::Relaxed);
            }
            let _ = calls.send(Call { kind, id, body });
        }),
    )?;
    native.set(
        "urlParse",
        Func::from(|href: String, base: Opt<Option<String>>| {
            let url = match base.0.flatten() {
                Some(base) => url::Url::parse(&base).and_then(|base| base.join(&href)),
                None => url::Url::parse(&href),
            };
            url.ok().map(|url| url_parts(&url))
        }),
    )?;
    native.set(
        "urlSet",
        Func::from(|href: String, part: String, value: String| {
            let mut url = url::Url::parse(&href).ok()?;
            use url::quirks;
            let _ = match part.as_str() {
                "protocol" => quirks::set_protocol(&mut url, &value),
                "username" => quirks::set_username(&mut url, &value),
                "password" => quirks::set_password(&mut url, &value),
                "host" => quirks::set_host(&mut url, &value),
                "hostname" => quirks::set_hostname(&mut url, &value),
                "port" => quirks::set_port(&mut url, &value),
                "pathname" => {
                    quirks::set_pathname(&mut url, &value);
                    Ok(())
                }
                "search" => {
                    quirks::set_search(&mut url, &value);
                    Ok(())
                }
                "hash" => {
                    quirks::set_hash(&mut url, &value);
                    Ok(())
                }
                _ => Err(()),
            };
            Some(url_parts(&url))
        }),
    )?;
    native.set("utf8Encode", Function::new(ctx.clone(), utf8_encode)?)?;
    native.set(
        "utf8Decode",
        Func::from(|bytes: TypedArray<'_, u8>| String::from_utf8_lossy(&read(&bytes)).into_owned()),
    )?;
    native.set(
        "base64Encode",
        Func::from(|bytes: TypedArray<'_, u8>| {
            base64::engine::general_purpose::STANDARD.encode(read(&bytes))
        }),
    )?;
    native.set("base64Decode", Function::new(ctx.clone(), base64_decode)?)?;
    native.set("hash", Function::new(ctx.clone(), hash)?)?;
    native.set("random", Function::new(ctx.clone(), random)?)?;
    ctx.globals().set("__native", native)
}

fn url_parts(url: &url::Url) -> String {
    use url::quirks;
    serde_json::json!({
        "href": quirks::href(url),
        "origin": quirks::origin(url),
        "protocol": quirks::protocol(url),
        "username": quirks::username(url),
        "password": quirks::password(url),
        "host": quirks::host(url),
        "hostname": quirks::hostname(url),
        "port": quirks::port(url),
        "pathname": quirks::pathname(url),
        "search": quirks::search(url),
        "hash": quirks::hash(url),
    })
    .to_string()
}

/// Copies the bytes out, so nothing the script does later can change them underneath.
fn read(bytes: &TypedArray<'_, u8>) -> Vec<u8> {
    // SAFETY: the copy is made before any script can run again and take the bytes away.
    unsafe { bytes.as_bytes() }.map_or_else(Vec::new, <[u8]>::to_vec)
}

fn utf8_encode<'js>(ctx: Ctx<'js>, text: String) -> rquickjs::Result<TypedArray<'js, u8>> {
    TypedArray::new(ctx, text.into_bytes())
}

/// Reads both alphabets, with or without the padding, as browsers and Node do.
fn base64_decode<'js>(ctx: Ctx<'js>, text: String) -> rquickjs::Result<TypedArray<'js, u8>> {
    let plain: String = text
        .chars()
        .filter_map(|char| match char {
            '-' => Some('+'),
            '_' => Some('/'),
            char if char.is_ascii_alphanumeric() || char == '+' || char == '/' => Some(char),
            _ => None,
        })
        .collect();
    let bytes = base64::engine::GeneralPurpose::new(
        &base64::alphabet::STANDARD,
        base64::engine::GeneralPurposeConfig::new()
            .with_decode_padding_mode(base64::engine::DecodePaddingMode::Indifferent)
            .with_decode_allow_trailing_bits(true),
    )
    .decode(plain)
    .unwrap_or_default();
    TypedArray::new(ctx, bytes)
}

fn hash<'js>(
    ctx: Ctx<'js>,
    kind: String,
    key: Value<'js>,
    bytes: TypedArray<'js, u8>,
) -> rquickjs::Result<TypedArray<'js, u8>> {
    let key = TypedArray::<u8>::from_value(key).ok();
    let key = key.as_ref().map(read);
    let bytes = read(&bytes);
    macro_rules! digest {
        ($hash:ty) => {{
            match &key {
                Some(key) => Hmac::<$hash>::new_from_slice(key)
                    .map(|mut mac| {
                        mac.update(&bytes);
                        mac.finalize().into_bytes().to_vec()
                    })
                    .unwrap_or_default(),
                None => <$hash as sha2::Digest>::digest(&bytes).to_vec(),
            }
        }};
    }
    let made = match kind.as_str() {
        "md5" => digest!(md5::Md5),
        "sha1" => digest!(sha1::Sha1),
        "sha256" => digest!(sha2::Sha256),
        "sha384" => digest!(sha2::Sha384),
        "sha512" => digest!(sha2::Sha512),
        _ => {
            return Err(rquickjs::Exception::throw_message(
                &ctx,
                &format!("Misty can't hash with {kind}."),
            ))
        }
    };
    TypedArray::new(ctx, made)
}

fn random<'js>(ctx: Ctx<'js>, count: usize) -> rquickjs::Result<TypedArray<'js, u8>> {
    let mut bytes = vec![0; count.min(65_536)];
    if getrandom::fill(&mut bytes).is_err() {
        return Err(rquickjs::Exception::throw_message(
            &ctx,
            "This computer gave no random numbers.",
        ));
    }
    TypedArray::new(ctx, bytes)
}
