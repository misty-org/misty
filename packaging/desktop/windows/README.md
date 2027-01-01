# Building for Windows

## On Windows

You need npm packages installed, the Rust toolchain in `rust-toolchain.toml`, Zig 0.16, and Visual Studio's MSVC build tools with a Windows SDK. The first build fetches Ghostty's source from GitHub.

- Release: `npm run tauri -- build --target x86_64-pc-windows-msvc`
- Development: `npm run tauri -- dev`

`misty-agents` must sit beside the app's program. The login host keeps its own versioned copy.

## The console host

By default Misty uses the console host built into Windows. To ship Microsoft's newer one in an x64 build, which clicking notifications needs, set `MISTY_WINDOWS_CONPTY_PACKAGE` to a local copy of the exact package named in [conpty.json](conpty.json). The build checks its digests and Microsoft's signature, which needs `dotnet` and PowerShell. Do not change those files when packaging or signing. ARM64 always uses the built-in one.

## From another system

You need the Rust MSVC target, LLVM tools, Zig and cargo-xwin with the clang-cl backend. Set `XWIN_CACHE_DIR` to the prepared cache, which holds `xwin/DONE`, `xwin/sdk` and `xwin/crt`. With your own toolchain, leave it unset and set `LIBGHOSTTY_VT_WINDOWS_LIBC` to its Zig libc file.

```sh
node scripts/agents_program.ts build --target x86_64-pc-windows-msvc --offline
```

## Check it

```sh
node --test scripts/agents_program.test.ts scripts/windows_workers.test.ts scripts/run_windows_desktop.test.ts
cargo test --locked --manifest-path desktop/src-tauri/Cargo.toml -p misty-core --lib -- login_item
```

Before a release, also install it on real Windows, check the signatures, use a terminal, and reconnect after restarting the host.
