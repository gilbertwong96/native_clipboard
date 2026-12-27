# NativeClipboard Design

- **Status:** Approved
- **Hex package:** `native_clipboard`
- **OTP application:** `:native_clipboard`
- **Public module:** `NativeClipboard`
- **NIF module:** `NativeClipboard.NIF`
- **Rust crate:** `native_clipboard_nif`

## 1. Summary

`native_clipboard` is a standalone Elixir library for accessing the operating
system clipboard through a precompiled NIF. It provides reliable text, image,
and file-path clipboard operations on desktop platforms without spawning
`pbcopy`, `xclip`, `powershell`, or other external commands.

The API is intentionally small. Platform-specific behavior is hidden behind
one public module, capability detection, and a normalized result/error model.
The library does **not** depend on Pie or any terminal framework. A terminal
UI such as Pie uses it as an optional fast path and keeps its own command-line
and OSC 52 fallback chain.

## 2. Motivation

Shell-based clipboard implementations are portable in name only. They differ
in availability, encoding, timeout behavior, and what data they can access:

- `pbcopy`/`xclip`/`clip` generally handle text only.
- Images require platform APIs (`NSPasteboard`, Win32 clipboard formats, X11
  selections with INCR transfer).
- Finder file copies are `NSURL` file URLs on the pasteboard, not plain text.
- Windows text is UTF-16 on the clipboard; going through console tools risks
  code-page corruption.
- Command execution adds process startup latency, can hang, and makes success
  dependent on PATH and installed tools.
- OSC 52 is terminal-dependent and cannot be verified as a system clipboard
  write. It is a transport fallback, not a native clipboard implementation.

Pi's `@earendil-works/pi-tui` native clipboard helper demonstrates the value
of a small native module: direct OS access, asynchronous work, explicit
success/failure, and graceful fallback when the native module is unavailable.
`native_clipboard` applies the same separation of concerns in Elixir, using a
Rustler NIF instead of Node N-API.

## 3. Goals and Non-Goals

### Goals

- Provide native clipboard reads/writes with deterministic success and error
  results.
- Support text, images, and (where available) file paths.
- Never block normal BEAM schedulers during clipboard I/O.
- Ship precompiled artifacts for common desktop targets; no compiler required
  at installation time.
- Behave predictably when the NIF is unavailable or a platform operation is
  unsupported: never crash the VM, never pretend an operation succeeded.
- Keep the library independent of Pie, terminal emulators, and CLI fallback
  policy.
- Keep clipboard contents out of logs and error messages.

### Non-Goals (v1)

- Spawning `pbcopy`, `xclip`, `xsel`, `wl-copy`, `clip.exe`, or PowerShell.
- Emitting OSC 52 or interacting with a terminal emulator.
- Writing images or file lists to the clipboard.
- Converting `get_image/0` results to PNG (including a `get_png/0` helper).
  `get_image/0` returns the OS-native bytes with an accurate MIME type; an
  opt-in conversion helper is a possible later addition.
- X11/Wayland clipboard ownership or native Wayland clipboard protocols (see
  platform scope below).
- Keyboard modifier state, console input setup, window management, or other
  non-clipboard platform APIs. Those belong in a separate platform library if
  needed.
- A persistent background process or supervision tree.

## 4. Prior Art and Design Choices

The library follows the capabilities and tri-state semantics of Pi's native
clipboard helper:

- `undefined` means the native helper is unavailable.
- `null` means the clipboard is available but empty.
- An error means the OS operation failed.

Differences from Pi's implementation:

| Pi TUI native addon | `native_clipboard` |
| --- | --- |
| Node N-API, handwritten `napi.h` | Rustler NIF (`native_clipboard_nif`) |
| `.node` prebuilds in npm package | RustlerPrecompiled NIF artifacts |
| `libxcb` on Linux | Pure-Rust X11 protocol (`x11rb`) to avoid a runtime `libxcb` dependency |
| Worker thread per async operation | NIF scheduled on `DirtyIo` scheduler with bounded OS waits |
| Coding agent owns command/OSC 52 fallback | Fallback belongs to the consumer; this library is native-only |

Rustler is chosen over a handwritten C NIF because:

- Rust gives stronger memory and type safety around pointer-heavy OS APIs.
- Platform bindings (`objc2`, `windows`, `x11rb`) are mature and easier to
  build with `cfg(target_os)`.
- RustlerPrecompiled provides checksum-verified prebuilt artifacts and an
  optional source-build path.
- It keeps the native code isolated in one crate without adding runtime
  dependencies to the host application.

## 5. Scope and Platform Matrix

The v1 target matrix is:

| Platform | `get_text` | `set_text` | `get_image` | `get_file_paths` | Notes |
| --- | --- | --- | --- | --- | --- |
| macOS | Yes | Yes | Yes | Yes | `NSPasteboard`; TIFF converted to PNG; Finder file URLs |
| Windows | Yes | Yes | Yes | Yes | `CF_UNICODETEXT`; PNG preferred, DIB returned as BMP; `CF_HDROP` file paths |
| Linux / X11 | Yes | No | Yes | No | Requires `DISPLAY`; 50 MiB cap; 2 s bounded read; no `text/uri-list` file paths in v1 |
| Linux / Wayland | No | No | No | No | Native backend reports unavailable; consumers use `wl-paste`/`wl-copy` |
| Other/unsupported | No | No | No | No | NIF unavailable; calls return `{:error, :unavailable}` |

Linux deliberately keeps native support read-only:

- X11 clipboard writes require a process to retain selection ownership after
  the call returns.
- Wayland clipboard access is compositor/protocol-specific and typically
  requires a short-lived helper process that remains alive to serve the
  selection.
- Both are better served by the consumer's command-line fallback in v1.

## 6. Public API

### 6.1 Data and result types

```elixir
@type error ::
        :unavailable
        | :unsupported
        | :timeout
        | :too_large
        | {:os_error, {step :: atom(), code :: integer()}}
        | {:invalid_text, :input | :clipboard}

@type image :: %{
        data: binary(),
        mime_type: String.t()
      }
```

Rules:

- `{:ok, value}` means the OS clipboard was accessed successfully.
- `{:ok, nil}` means the clipboard was accessible but contains no value of the
  requested kind. It is not an error.
- `{:error, :unavailable}` means no native backend is usable for this runtime
  (NIF missing, unsupported OS/arch, or no X11 display).
- `{:error, :unsupported}` means the NIF is loaded but this operation is not
  implemented on the current platform (for example `set_text/1` on Linux).
- Error messages must never include clipboard contents.
- `{:os_error, {step, code}}`: `step` is a fixed atom naming the failed
  operation (for example `:open_clipboard`, `:set_clipboard_data`,
  `:x11_connect`, `:selection_request`) and `code` is the native error code
  (Win32 error code, errno, or X11 error code). Neither field carries
  clipboard data.
- `{:invalid_text, :input}` reports invalid UTF-8 or an embedded NUL byte
  passed to `set_text/1`; `{:invalid_text, :clipboard}` reports malformed text
  read from the OS clipboard (invalid UTF-8 bytes or unpaired UTF-16
  surrogates).

### 6.2 Functions

```elixir
@spec available?() :: boolean()
@spec capabilities() :: %{
        backend: :native | :unavailable,
        platform: :darwin | :win32 | :linux_x11 | :unsupported,
        get_text: boolean(),
        set_text: boolean(),
        get_image: boolean(),
        get_file_paths: boolean()
      }

@spec get_text() :: {:ok, String.t() | nil} | {:error, error()}
@spec set_text(String.t()) :: :ok | {:error, error()}
@spec get_image() :: {:ok, image() | nil} | {:error, error()}
@spec get_file_paths() :: {:ok, [String.t()] | nil} | {:error, error()}
```

Examples:

```elixir
iex> NativeClipboard.capabilities()
%{
  backend: :native,
  platform: :darwin,
  get_text: true,
  set_text: true,
  get_image: true,
  get_file_paths: true
}

iex> NativeClipboard.set_text("hello")
:ok

iex> NativeClipboard.get_text()
{:ok, "hello"}

iex> {:ok, %{data: data, mime_type: mime_type}} = NativeClipboard.get_image()

iex> {mime_type, binary_part(data, 0, 4)}
{"image/png", <<137, 80, 78, 71>>}
```

`available?/0` is true when the NIF is loaded and the current platform/runtime
backend can be used. `capabilities/0` is the machine-readable version of the
same information and is the recommended check for a consumer that wants to
choose between a native path and its own fallback.

`platform` describes the selected native backend, not the host OS:
`:linux_x11` requires `DISPLAY` set and a non-Wayland session
(`WAYLAND_DISPLAY` unset and `XDG_SESSION_TYPE` not `wayland`). Wayland
sessions (even when XWayland sets `DISPLAY`), headless Linux, and all other
unsupported systems report `platform: :unsupported`, `backend: :unavailable`,
and `false` for every capability boolean.

`capabilities/0` and `available?/0` are cheap environment checks: they verify
the NIF is loaded, the OS/architecture has a backend, and (on Linux) that
`DISPLAY` is set and no Wayland session is detected. They never open an X11
connection. A stale or unreachable display still reports `:linux_x11` with
capabilities true until a call fails; the call then returns an `:os_error`
(for example `{:error, {:os_error, {:x11_connect, code}}}`), and consumers
should fall back on any error return, not only `:unavailable`.

`get_image/0` returns the bytes in the format exposed by the OS implementation
and an accurate MIME type. macOS converts TIFF pasteboard data to PNG. Windows
returns PNG when the pasteboard exposes a PNG format, otherwise a BMP image.
Linux returns the most-preferred supported image type offered by the X11
selection owner. The library does not transcode arbitrary image formats in v1;
callers that need PNG can convert the returned bytes themselves. An opt-in
conversion helper (such as `get_png/0`) is intentionally deferred; if added
later it will be a separate function and will not change `get_image/0`. If the
clipboard exposes only image formats the library does not handle (for example
an X11 owner offering only `image/avif`), `get_image/0` returns `{:ok, nil}`.

`get_file_paths/0` returns a list of absolute UTF-8 paths: POSIX paths on
macOS and Windows paths (for example `C:\Users\...`) on Windows. Directories
are included and pasteboard order is preserved.

### 6.3 Platform operation rules

- All text returned by `get_text/0` is valid UTF-8.
- Invalid UTF-8/UTF-16 input or clipboard data returns
  `{:error, {:invalid_text, :input | :clipboard}}` rather than silently
  truncating or replacing bytes. `set_text/1` also rejects strings containing
  an embedded NUL byte (`<<0>>`) with `{:error, {:invalid_text, :input}}`,
  because OS text clipboard formats are NUL-terminated.
- A successful `set_text/1` means the OS accepted the clipboard write. It does
  not promise that a clipboard manager or another process will not overwrite
  it afterward.
- The clipboard is process-global OS state. Concurrent operations are
  permitted, but last-writer-wins semantics apply; the library does not
  provide transactional isolation between processes. The library also does
  not serialize its own calls: two concurrent writes in one VM can contend on
  the OS clipboard, and one may fail with an OS error (for example
  `{:error, {:os_error, {:open_clipboard, code}}}` on Windows) despite valid
  arguments. Callers that need serialized writes must serialize them at their
  level.
- `set_text/1` validates UTF-8 in Elixir before calling the NIF and returns
  `{:error, {:invalid_text, :input}}` for non-UTF-8 binaries or embedded NUL
  bytes; the NIF never raises on malformed input.
- Writes are not transactional. Both write paths prepare their buffers before
  clearing the clipboard where possible, but a failure after the clear step
  can leave the clipboard empty. `set_text/1` does not snapshot or restore
  previous contents.
- Each getter reads its own clipboard type independently. A clipboard may hold
  text, an image, and a file list at once; a missing kind returns `{:ok, nil}`,
  not an error.
- A 50 MiB per-value cap protects the VM from runaway X11 transfers and
  oversized allocations; exceeding it returns `{:error, :too_large}`. The cap
  covers text bytes, image bytes, and the total encoded size of a file-path
  list, and is enforced before allocation where the OS reports a size and
  during INCR accumulation and `DROPFILES` parsing.

## 7. Architecture

```text
NativeClipboard
  ├── capability detection and runtime environment checks
  ├── public API and error normalization
  └── NativeClipboard.Backend (internal behaviour)
        └── NativeClipboard.Backend.Native
              └── NativeClipboard.NIF (Rustler-generated stubs)
                    └── native/native_clipboard_nif (Rust cdylib)
                          ├── src/lib.rs
                          ├── src/clipboard.rs
                          ├── src/darwin.rs
                          ├── src/windows.rs
                          ├── src/linux_x11.rs
                          └── src/error.rs
```

The backend behaviour is an internal seam for tests and future platform
implementations. It is not a public configuration API in v1. Tests can inject
a fake backend to verify Elixir-level result/error mapping without touching
the real OS clipboard.

Rustler stubs raise `:nif_not_loaded` when the shared library is not loaded.
`NativeClipboard.Backend.Native` checks whether the NIF module is loaded and
its functions exported, and maps any missing or unloadable NIF to
`{:error, :unavailable}` / `backend: :unavailable`. No public function raises
because the native library is absent.

The NIF crate uses compile-time `cfg(target_os)` dispatch. All NIF functions
return explicit tagged terms; no NIF function panics across the FFI boundary.
All blocking operations are bounded and avoid `unwrap`/exclusive locks around
OS calls.

## 8. Native Backend Details

### 8.1 Scheduling and blocking

Clipboard calls are blocking OS I/O and must run on `DirtyIo` schedulers.
Normal BEAM schedulers must never be occupied by a clipboard wait. Every
exported NIF is declared with
`#[rustler::nif(schedule = "DirtyIo")]`.

Each operation has an internal bound:

- X11: 2 second deadline shared across target discovery, selection request,
  INCR chunks, and property reads.
- Windows: `OpenClipboard` retries 10 times with 5 ms sleeps (approximately
  50 ms), then returns an OS error.
- macOS: direct pasteboard access, with no unbounded wait. TIFF-to-PNG
  conversion is bounded by the input image size and the 50 MiB cap. There is
  no watchdog thread: in a logged-in GUI session pasteboard calls return
  promptly, while headless/SSH sessions without a WindowServer session are
  outside the supported environment and may return empty or an OS error.

The library does not own a persistent worker process or background thread.
The NIF call itself is a bounded dirty-I/O operation; callers that need
non-blocking composition can wrap calls in `Task.async/1` at the application
level.

### 8.2 macOS (Darwin)

- Framework bindings: AppKit, Foundation, CoreGraphics via `objc2` crates.
- `NSPasteboard.generalPasteboard` for all operations.
- Text: `NSPasteboardTypeString` (UTF-8).
- Write: `clearContents` followed by `setString:forType:`.
- Image: prefer `NSPasteboardTypePNG`; otherwise read TIFF and convert it to
  PNG with `NSBitmapImageRep` (matching Pi's native behavior). macOS
  `get_image/0` therefore always returns `image/png`.
- File paths: read `NSURL` objects with
  `NSPasteboardURLReadingFileURLsOnlyKey`, convert to POSIX UTF-8 paths, and
  preserve pasteboard order. Directories are included; no file URLs gives
  `{:ok, nil}`.
- Pasteboard calls run on the DirtyIo thread; no main-thread AppKit UI objects
  are used.
- No Accessibility permission is required for pasteboard access.
- Prebuild targets: `aarch64-apple-darwin`, `x86_64-apple-darwin`.

### 8.3 Windows

- Bindings: `windows` crate (`Win32_System_DataExchange`,
  `Win32_System_Memory`, `Win32_UI_WindowsAndMessaging`, etc.).
- Text: `CF_UNICODETEXT` read/write, converted to/from UTF-16. Read data with
  unpaired surrogates returns `{:error, {:invalid_text, :clipboard}}`.
- Write: retry `OpenClipboard` (10 attempts × 5 ms), `EmptyClipboard`,
  allocate movable global memory, `SetClipboardData`, and close the clipboard.
  A hidden message-only `STATIC` owner window (`HWND_MESSAGE`) is created and
  destroyed on the same DirtyIo thread for each write, matching Pi's behavior
  in no-console processes.
- Image: prefer the registered `PNG` clipboard format
  (`RegisterClipboardFormatW("PNG")`); otherwise read `CF_DIBV5`/`CF_DIB`,
  prepend a 14-byte `BITMAPFILEHEADER`, and return BMP bytes with MIME type
  `image/bmp`. DIB header variants (core/info headers, bitfields, palettes)
  are accounted for when computing the pixel offset.
- File paths: read `CF_HDROP`. Parse the `DROPFILES` header and the
  double-NUL-terminated UTF-16 path list, return absolute UTF-8 Windows paths
  in pasteboard order, and cap the total size at 50 MiB. `capabilities().get_file_paths`
  is true.
- Prebuild targets: `x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`.

### 8.4 Linux / X11

- Bindings: `x11rb` (pure Rust X11 protocol over Unix sockets), not `libxcb`,
  so prebuilt NIFs do not require a matching system `libxcb.so.1`.
- Only enabled when `DISPLAY` is present and the session is not Wayland
  (`WAYLAND_DISPLAY` unset and `XDG_SESSION_TYPE` not `wayland`); XWayland is
  ignored even when `DISPLAY` is set. Otherwise `available?/0` is false and
  `capabilities()` reports `platform: :unsupported`, `backend: :unavailable`.
- Read flow: connect to X11, create a small hidden window, intern atoms
  (`CLIPBOARD`, `TARGETS`, `INCR`, text/image MIME types), request selection
  conversion, and read properties until completion or the 2 second deadline.
- Connection addresses: the local X11 Unix socket, or `localhost` / IP-literal
  `DISPLAY` values over TCP with a deadline-bounded `connect_timeout`. Remote
  hostnames are not resolved (avoiding an unbounded DNS lookup) and return
  `{:os_error, {:x11_connect, _}}`.
- Text targets, in preference order: `text/plain;charset=utf-8`,
  `text/plain;charset=UTF-8`, `UTF8_STRING`, `text/plain`, `STRING`
  (`STRING` is Latin-1 converted to UTF-8; `text/plain` falls back to Latin-1
  when it is not valid UTF-8).
- Image targets, in preference order: `image/png`, `image/jpeg`,
  `image/webp`, `image/gif`, `image/bmp`, `image/tiff`.
- Support X11 `INCR` transfer with the same 50 MiB cap as Pi's helper.
- Result mapping: no `CLIPBOARD` selection owner, no supported target in
  `TARGETS`, or an owner refusal during conversion returns `{:ok, nil}`. A
  supported target that transfers zero bytes returns `{:ok, ""}` for text and
  `{:ok, nil}` for an image. X11 protocol or transport errors return
  `{:error, {:os_error, {step, code}}}`; expiry of the shared 2 s deadline at
  any stage, including mid-INCR, returns `{:error, :timeout}` and discards
  partial bytes; exceeding 50 MiB returns `{:error, :too_large}`.
- No X11 `set_text/1` in v1: selection ownership outlives the NIF call and is
  intentionally delegated to command-line tools or terminal fallback.
- No file-path reads in v1: `text/uri-list` is not parsed and
  `capabilities().get_file_paths` is false.
- Prebuild targets: GNU and musl, x86_64 and aarch64 Linux.

### 8.5 Wayland and remote/headless environments

The native NIF does not implement Wayland clipboard protocols. Wayland is
reported as unavailable/unsupported, and consumers should use `wl-paste` /
`wl-copy` or their terminal transport. Remote sessions (SSH, mosh, containers)
are likewise outside the native library; OSC 52 belongs to the terminal layer,
not this package. On Wayland sessions (including XWayland sessions where
`DISPLAY` is set, detected via `WAYLAND_DISPLAY` or `XDG_SESSION_TYPE=wayland`)
and headless Linux (no `DISPLAY`), `capabilities()` reports
`platform: :unsupported`, `backend: :unavailable`, and all capability
booleans false.

## 9. Packaging and NIF Loading

- `mix.exs` depends on `rustler_precompiled` and on `rustler` as an optional
  dependency for source builds.
- The NIF crate is named `native_clipboard_nif`, lives at
  `native/native_clipboard_nif`, and builds as a `cdylib`.
- Precompiled artifacts are published per release and pinned by version and
  checksum in generated `checksum-*.exs` files.
- `targets` is configured explicitly as: `aarch64-apple-darwin`,
  `x86_64-apple-darwin`, `x86_64-pc-windows-msvc`,
  `aarch64-pc-windows-msvc`, `x86_64-unknown-linux-gnu`,
  `x86_64-unknown-linux-musl`, `aarch64-unknown-linux-gnu`, and
  `aarch64-unknown-linux-musl`. The RustlerPrecompiled default list omits
  `aarch64-pc-windows-msvc` and includes targets this library does not ship.
- NIF loading uses the default NIF version 2.15, which works on OTP 22+ and
  therefore on the OTP 29 baseline:

  ```elixir
  # Pseudocode; exact options are finalized in implementation.
  use RustlerPrecompiled,
    otp_app: :native_clipboard,
    crate: "native_clipboard_nif",
    base_url: "https://github.com/gilbertwong96/native_clipboard/releases/download/v#{@version}",
    version: @version,
    targets: @targets,
    force_build: System.get_env("NATIVE_CLIPBOARD_BUILD") == "1"
  ```

- RustlerPrecompiled resolves and downloads the artifact at compile time.
  Targets with no artifact fall back to a source build when the optional
  `:rustler` dependency is available; source builds are opt-in for
  contributors and unsupported targets via the environment flag above or
  `config :native_clipboard, build_from_source: true`. Without that, compiling
  for an unlisted target fails.
- The runtime "missing NIF" guarantee applies after compilation: if the shared
  library cannot be loaded at runtime, public API calls return
  `{:error, :unavailable}`, `available?/0` is false, and `capabilities()`
  reports `backend: :unavailable` instead of raising.
- Hex package contents exclude `_build`, `target`, and temporary test files;
  `checksum-*.exs` files and necessary documentation are included.
- Baseline toolchain: Elixir `~> 1.20` (matching the generated scaffold and
  the Pie consumer), OTP 29+ for development and CI, Rust stable for source
  builds. NIF version 2.15 itself runs on OTP 22+.

## 10. Consumer Integration

`native_clipboard` is a building block, not a complete terminal clipboard
policy. A consumer such as Pie keeps a facade (for example
`Pie.TUI.Clipboard`) that composes:

```text
NativeClipboard native backend
  → platform command fallback (pbcopy / clip / xclip / xsel / wl-copy / ...)
  → OSC 52 for remote/headless terminals
  → explicit user-facing error
```

The consumer decides fallback order and user-facing messages based on its
environment. The native library only reports whether the native operation
succeeded, was empty, was unavailable, or failed.

## 11. Testing Strategy

1. **Rust unit tests** for platform modules where possible: UTF-16 conversion
   and surrogate validation, MIME selection, `DROPFILES` parsing, INCR chunk
   assembly, size limits, error mapping.
2. **Elixir unit tests** with the internal backend seam:
   - `available?/0` and `capabilities/0` mapping, including Wayland and
     no-`DISPLAY` Linux cases;
   - `{:ok, nil}` vs `{:ok, value}` vs error tuple translation;
   - UTF-8/too-large/timeout error normalization;
   - no content in error messages.
3. **Platform integration tests** (opt-in, because the clipboard is global
   state and tests can destroy user clipboard contents):
   - macOS: `NATIVE_CLIPBOARD_INTEGRATION=1`; text round-trip, PNG/TIFF image
     read, Finder-style file URL read.
   - Windows: opt-in PowerShell runner; text round-trip, PNG and DIB image
     read, `CF_HDROP` file-path read.
   - Linux: run under `xvfb-run` with `xclip`; text/image reads, INCR
     transfer, empty clipboard, no-DISPLAY unavailable case.
4. **Precompiled artifact smoke tests** in CI: install from Hex/release,
   verify NIF loads on each matrix target and `capabilities/0` matches the
   target.
5. **No destructive clipboard test in the default `mix test` path.** Default
   tests use the fake backend and never touch the real user clipboard.

## 12. Security and Privacy

- No shell invocation, no temporary files, and no network access.
- Clipboard bytes are never logged or included in exception/error messages.
- Inputs and OS buffers are bounded by the 50 MiB cap.
- Text is validated as UTF-8/UTF-16; malformed data produces an explicit error.
- Rust ownership keeps allocated OS buffers released on all success/error
  paths; no global mutable clipboard state is kept in the NIF.
- Platform permission requirements are the OS ones (macOS pasteboard access
  does not require Accessibility; Wayland/remote policies are delegated to
  the consumer fallback).

## 13. Alternatives Considered

- **Shell commands only** (`pbcopy`, `xclip`, `clip`, PowerShell): rejected for
  images, file paths, encoding, latency, missing-tool variance, and inability
  to verify success reliably.
- **OSC 52 only**: rejected because it is terminal-mediated, unverifiable,
  usually size-limited, and fails in terminals without clipboard passthrough.
- **Handwritten C/Objective-C NIF like Pi's N-API helper**: rejected for
  development velocity, memory safety, and cross-platform packaging; Rustler
  provides the same OS-level access with safer bindings and precompiled
  distribution.
- **A single library that includes command and OSC 52 fallbacks**: rejected so
  the native package stays deterministic and reusable; fallback policy is
  terminal/application-specific.

## 14. Milestones

1. **Scaffold and contracts**: public API, types, capability model, NIF
   unavailable guard, fake backend, docs, CI skeleton.
2. **Native text**: NIF crate, RustlerPrecompiled setup, macOS/Windows/Linux
   text reads, macOS/Windows text writes.
3. **Images and file paths**: macOS image/file URLs, Windows image formats
   and `CF_HDROP` file paths, Linux X11 image/INCR.
4. **Release hardening**: prebuilt matrix (eight targets), checksum smoke
   tests, Linux Xvfb integration, documentation review.
5. **Consumer integration**: optional dependency in Pie with native-first
   clipboard facade and existing fallback tests.

## 15. Resolved Decisions

- **Windows file paths:** `CF_HDROP` file-path reads are in v1; Linux stays
  without file-path support in v1.
- **Image format contract:** `get_image/0` returns native bytes with an
  accurate MIME type and does not guarantee PNG. An opt-in conversion helper
  (such as `get_png/0`) may be added later and will not change `get_image/0`.
- **Timeout:** the X11 2 s and Windows ≈50 ms bounds are fixed internal
  limits; no timeout argument in v1.
- **License:** MIT.
- **Error detail shape:** `{:os_error, {step, code}}` and
  `{:invalid_text, :input | :clipboard}` carry no clipboard data.
- **Platform reporting:** `platform` names the usable native backend;
  Wayland or headless Linux reports `:unsupported` / `:unavailable`.
- **Wayland sessions:** detected via `WAYLAND_DISPLAY` or
  `XDG_SESSION_TYPE=wayland`; they report `:unsupported` / `:unavailable` even
  when XWayland sets `DISPLAY`, so consumers use `wl-paste` / `wl-copy`.

### Deferred / possible follow-ups

- Opt-in `get_png/0` conversion helper.
- Linux `text/uri-list` file-path reads.
- Configurable per-call timeout.
- Native Wayland backend.
- Windows/Linux image normalization to PNG.
