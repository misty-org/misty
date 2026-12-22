# Windows terminal workers

Use the desktop checkout with its locked npm dependencies, the pinned Rust toolchain, Zig 0.16.0 and Visual Studio's MSVC build tools with a Windows SDK. The first Cargo build needs the pinned terminal dependency source and its subdependencies. The desktop build task uses both Cargo lockfiles, requests the static MSVC runtime, and checks the architecture of both worker images before replacing the pair.

## Native Windows

Run `npm run tauri -- build --target x86_64-pc-windows-msvc` from the app root. For development use `npm run tauri -- dev`. The host and TUI are siblings in the development build and installed desktop. The login host also keeps a private versioned copy.

The default runtime is Windows system ConPTY. The app-local runtime also enables the console host used for notification activation. To include it in an x64 build, set `MISTY_WINDOWS_CONPTY_PACKAGE` to a local copy of the exact Microsoft NuGet package pinned in [conpty.json](conpty.json). The build checks the archive, payload and license digests, verifies the PE machines, and maps only three runtime files, the marker and two third-party notices into the Tauri bundle. On Windows this step also needs `dotnet nuget verify` and PowerShell's Authenticode verification. Keep the Microsoft binaries byte-for-byte intact through packaging and signing. The host checks the pinned digests again when staging its private copy. The ARM64 target uses system ConPTY.

## Cross-building workers

Use a preconfigured Rust MSVC target, LLVM tools, Zig and cargo-xwin with the clang-cl backend. Set `XWIN_CACHE_DIR` to the prepared cache containing `xwin/DONE`, `xwin/sdk` and `xwin/crt`. The task checks the cache and builds Ghostty's Zig libc file for the same architecture. For an existing custom cross toolchain, leave `XWIN_CACHE_DIR` unset and set `LIBGHOSTTY_VT_WINDOWS_LIBC` to its Zig libc file. That toolchain also needs to supply Rust's linker and C/C++ settings.

The following builds the two worker executables without starting the desktop.

```sh
node tasks/agents_program.ts build --target x86_64-pc-windows-msvc --offline
```

## Verification

```sh
node --test tasks/agents_program.test.ts tasks/windows_workers.test.ts tasks/run_windows_desktop.test.ts
cargo test --locked --manifest-path src-tauri/Cargo.toml -p protocol --lib -- login_item
```

The fixtures exercise matching and mismatched architectures, preconfigured SDK paths, resource hashes, synthetic archives and versioned copies. A release still needs a native Windows install, verification of the two worker signatures and Microsoft files, an interactive PTY and a reconnect after restarting the private host.
