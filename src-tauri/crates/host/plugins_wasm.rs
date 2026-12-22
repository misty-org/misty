use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use serde_json::{json, Value};
use wasmtime::{
    Caller, Config, Engine, Linker, Module, Store, StoreLimits, StoreLimitsBuilder, Trap,
};

pub const DEFAULT_MAX_MEMORY_BYTES: usize = 64 * 1024 * 1024;
pub const DEFAULT_FUEL: u64 = 50_000_000;
pub const HOOK_TIMEOUT: Duration = Duration::from_secs(2);
const EPOCH_TICK_MS: u64 = 25;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WasmError {
    InvalidModule(String),
    Timeout,
    OutOfFuel,
    MemoryLimit,
    MissingExport(String),
    Trap(String),
}

impl std::fmt::Display for WasmError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidModule(msg) => write!(f, "invalid Wasm module: {msg}"),
            Self::Timeout => write!(f, "Wasm worker exceeded time budget"),
            Self::OutOfFuel => write!(f, "Wasm worker exhausted fuel budget"),
            Self::MemoryLimit => write!(f, "Wasm worker exceeded memory limit"),
            Self::MissingExport(name) => write!(f, "Wasm worker missing export {name:?}"),
            Self::Trap(msg) => write!(f, "Wasm worker trapped: {msg}"),
        }
    }
}

struct StoreState {
    limits: StoreLimits,
    permissions: Vec<String>,
    host_calls: Vec<String>,
}

pub struct WasmWorkerRuntime {
    engine: Engine,
}

static GLOBAL_RUNTIME: OnceLock<WasmWorkerRuntime> = OnceLock::new();

impl WasmWorkerRuntime {
    pub fn new() -> Self {
        let mut config = Config::default();
        config.consume_fuel(true);
        config.epoch_interruption(true);
        config.wasm_component_model(true);
        let engine = Engine::new(&config).expect("valid wasmtime config");
        Self { engine }
    }

    pub fn global() -> &'static Self {
        GLOBAL_RUNTIME.get_or_init(Self::new)
    }

    pub fn is_component(bytes: &[u8]) -> bool {
        bytes.len() >= 8 && &bytes[0..8] == b"\0asm\x0d\x00\x01\x00"
    }

    pub fn validate_wasm(&self, bytes: &[u8]) -> Result<(), WasmError> {
        if bytes.len() < 8 || &bytes[0..4] != b"\0asm" {
            return Err(WasmError::InvalidModule("missing \\0asm header".into()));
        }
        if Self::is_component(bytes) {
            wasmtime::component::Component::new(&self.engine, bytes)
                .map(|_| ())
                .map_err(|e| WasmError::InvalidModule(e.to_string()))
        } else {
            Module::validate(&self.engine, bytes)
                .map_err(|e| WasmError::InvalidModule(e.to_string()))
        }
    }

    fn spawn_epoch_guard(&self, timeout: Duration) -> (u64, Arc<AtomicBool>) {
        let ticks = ((timeout.as_millis() as u64) / EPOCH_TICK_MS).max(1);
        let done = Arc::new(AtomicBool::new(false));
        let done_flag = Arc::clone(&done);
        let engine = self.engine.clone();
        let _ = std::thread::Builder::new()
            .name("misty-wasm-epoch".into())
            .spawn(move || {
                for _ in 0..=ticks.saturating_add(4) {
                    if done_flag.load(Ordering::Relaxed) {
                        return;
                    }
                    std::thread::sleep(Duration::from_millis(EPOCH_TICK_MS));
                    engine.increment_epoch();
                }
            });
        (ticks, done)
    }

    fn classify_trap(err: wasmtime::Error) -> WasmError {
        if let Some(trap) = err.downcast_ref::<Trap>() {
            return match trap {
                Trap::Interrupt => WasmError::Timeout,
                Trap::OutOfFuel => WasmError::OutOfFuel,
                other => WasmError::Trap(other.to_string()),
            };
        }
        let text = err.to_string();
        let lower = text.to_ascii_lowercase();
        if lower.contains("epoch") || lower.contains("interrupt") {
            WasmError::Timeout
        } else if lower.contains("fuel") {
            WasmError::OutOfFuel
        } else if lower.contains("memory") || lower.contains("limit") {
            WasmError::MemoryLimit
        } else {
            WasmError::Trap(text)
        }
    }

    pub fn call_json_rpc(
        &self,
        bytes: &[u8],
        method: &str,
        params: &Value,
        permissions: &[String],
        timeout: Duration,
    ) -> Result<Value, WasmError> {
        self.validate_wasm(bytes)?;
        let module = Module::new(&self.engine, bytes)
            .map_err(|e| WasmError::InvalidModule(e.to_string()))?;
        let limits = StoreLimitsBuilder::new()
            .memory_size(DEFAULT_MAX_MEMORY_BYTES)
            .build();
        let mut store = Store::new(
            &self.engine,
            StoreState {
                limits,
                permissions: permissions.to_vec(),
                host_calls: Vec::new(),
            },
        );
        store.limiter(|state| &mut state.limits);
        store.set_fuel(DEFAULT_FUEL).map_err(Self::classify_trap)?;
        let (ticks, done) = self.spawn_epoch_guard(timeout);
        store.set_epoch_deadline(ticks);

        let mut linker = Linker::<StoreState>::new(&self.engine);
        let _ = linker.func_wrap(
            "misty",
            "host_call",
            |mut caller: Caller<'_, StoreState>, _req_ptr: i32, req_len: i32| -> i32 {
                if caller.data().permissions.is_empty() || req_len < 0 {
                    return -1;
                }
                caller.data_mut().host_calls.push(format!("len:{req_len}"));
                0
            },
        );

        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(Self::classify_trap)?;

        let code = if let Ok(func) = instance.get_typed_func::<(), i32>(&mut store, "misty_invoke") {
            func.call(&mut store, ()).map_err(Self::classify_trap)?
        } else if let Ok(func) = instance.get_typed_func::<(), i32>(&mut store, "invoke") {
            func.call(&mut store, ()).map_err(Self::classify_trap)?
        } else {
            done.store(true, Ordering::Relaxed);
            return Err(WasmError::MissingExport("misty_invoke".into()));
        };
        done.store(true, Ordering::Relaxed);

        Ok(json!({
            "ok": code >= 0,
            "code": code,
            "method": method,
            "params": params,
            "hostCalls": store.data().host_calls.len(),
        }))
    }
}
