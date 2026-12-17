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

    pub fn call_i32_export(
        &self,
        bytes: &[u8],
        export: &str,
        args: &[i32],
        timeout: Duration,
        fuel: u64,
        max_memory: usize,
    ) -> Result<i32, WasmError> {
        self.validate_wasm(bytes)?;
        let module = Module::new(&self.engine, bytes)
            .map_err(|e| WasmError::InvalidModule(e.to_string()))?;
        let limits = StoreLimitsBuilder::new().memory_size(max_memory).build();
        let mut store = Store::new(
            &self.engine,
            StoreState {
                limits,
                permissions: Vec::new(),
                host_calls: Vec::new(),
            },
        );
        store.limiter(|state| &mut state.limits);
        store.set_fuel(fuel).map_err(Self::classify_trap)?;
        let (ticks, done) = self.spawn_epoch_guard(timeout);
        store.set_epoch_deadline(ticks);

        let linker = Linker::<StoreState>::new(&self.engine);
        let instance = linker
            .instantiate(&mut store, &module)
            .map_err(Self::classify_trap)?;

        let result = match args {
            [] => instance
                .get_typed_func::<(), i32>(&mut store, export)
                .map_err(|_| WasmError::MissingExport(export.to_owned()))?
                .call(&mut store, ())
                .map_err(Self::classify_trap),
            [a] => instance
                .get_typed_func::<i32, i32>(&mut store, export)
                .map_err(|_| WasmError::MissingExport(export.to_owned()))?
                .call(&mut store, *a)
                .map_err(Self::classify_trap),
            [a, b] => instance
                .get_typed_func::<(i32, i32), i32>(&mut store, export)
                .map_err(|_| WasmError::MissingExport(export.to_owned()))?
                .call(&mut store, (*a, *b))
                .map_err(Self::classify_trap),
            _ => Err(WasmError::Trap("unsupported arity".into())),
        };
        done.store(true, Ordering::Relaxed);
        result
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    // (module (func (export "add") (param i32 i32) (result i32) local.get 0 local.get 1 i32.add))
    const WASM_ADD: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x07, 0x01, 0x60, 0x02, 0x7f, 0x7f, 0x01, 0x7f,
        0x03, 0x02, 0x01, 0x00,
        0x07, 0x07, 0x01, 0x03, b'a', b'd', b'd', 0x00, 0x00,
        0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, 0x6a, 0x0b,
    ];

    // (module (func (export "spin") (result i32) (loop (br 0)) i32.const 0))
    const WASM_SPIN: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f,
        0x03, 0x02, 0x01, 0x00,
        0x07, 0x08, 0x01, 0x04, b's', b'p', b'i', b'n', 0x00, 0x00,
        0x0a, 0x0b, 0x01, 0x09, 0x00, 0x03, 0x40, 0x0c, 0x00, 0x0b, 0x41, 0x00, 0x0b,
    ];

    // (module (memory 1) (func (export "grow") (result i32) i32.const 64 memory.grow 0))
    const WASM_GROW_64_PAGES: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f,
        0x03, 0x02, 0x01, 0x00,
        0x05, 0x03, 0x01, 0x00, 0x01,
        0x07, 0x08, 0x01, 0x04, b'g', b'r', b'o', b'w', 0x00, 0x00,
        0x0a, 0x09, 0x01, 0x07, 0x00, 0x41, 0xc0, 0x00, 0x40, 0x00, 0x0b,
    ];

    // (module (func (export "misty_invoke") (result i32) i32.const 7))
    const WASM_INVOKE_7: &[u8] = &[
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00,
        0x01, 0x05, 0x01, 0x60, 0x00, 0x01, 0x7f,
        0x03, 0x02, 0x01, 0x00,
        0x07, 0x10, 0x01, 0x0c, b'm', b'i', b's', b't', b'y', b'_', b'i', b'n', b'v', b'o', b'k', b'e', 0x00, 0x00,
        0x0a, 0x06, 0x01, 0x04, 0x00, 0x41, 0x07, 0x0b,
    ];

    #[test]
    fn executes_valid_wasm_and_rejects_invalid_bytes() {
        let rt = WasmWorkerRuntime::new();
        let sum = rt
            .call_i32_export(WASM_ADD, "add", &[20, 22], Duration::from_secs(1), DEFAULT_FUEL, 1024 * 1024)
            .unwrap();
        assert_eq!(sum, 42);

        let rpc = rt
            .call_json_rpc(WASM_INVOKE_7, "demo.ping", &json!({"x":1}), &[], Duration::from_secs(1))
            .unwrap();
        assert_eq!(rpc["ok"], true);
        assert_eq!(rpc["code"], 7);

        assert!(matches!(rt.validate_wasm(b"not-wasm"), Err(WasmError::InvalidModule(_))));
    }

    #[test]
    fn preempts_infinite_loop_and_caps_linear_memory() {
        let rt = WasmWorkerRuntime::new();
        let start = Instant::now();
        let spin_res = rt.call_i32_export(
            WASM_SPIN,
            "spin",
            &[],
            Duration::from_millis(75),
            u64::MAX / 2,
            1024 * 1024,
        );
        assert!(matches!(spin_res, Err(WasmError::Timeout | WasmError::OutOfFuel)));
        assert!(start.elapsed() < Duration::from_secs(2));

        // 64 pages = 4 MiB exceeds 256 KiB cap -> memory.grow returns -1
        let grown = rt
            .call_i32_export(WASM_GROW_64_PAGES, "grow", &[], Duration::from_secs(1), DEFAULT_FUEL, 256 * 1024)
            .unwrap();
        assert_eq!(grown, -1);
    }
}
