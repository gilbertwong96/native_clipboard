# Changelog

All notable changes to this project are documented here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project
adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## Unreleased

## 0.1.0 - 2026-12-28

### Added

- `NativeClipboard` public API: `get_text/0`, `set_text/1`, `get_image/0` and
  `get_file_paths/0`, plus `available?/0` and `capabilities/0` for checking
  platform support before choosing the native path.
- File-path reads return absolute UTF-8 paths (POSIX paths on macOS, Windows
  paths on Windows), include directories, and preserve clipboard order.
- Deterministic results: `{:ok, value}`, `{:ok, nil}` when the clipboard holds
  no value of the requested kind, and errors `:unavailable`, `:unsupported`,
  `:timeout`, `:too_large`, `{:os_error, {step, code}}` and
  `{:invalid_text, :input | :clipboard}`. Clipboard data is never included in
  error terms or logs.
- macOS support through `NSPasteboard`: text reads and writes, PNG image reads
  (TIFF pasteboard data is converted to PNG), and file URLs returned as POSIX
  paths.
- Windows support through the Win32 clipboard API: `CF_UNICODETEXT` reads and
  writes, PNG or DIB/DIBV5-as-BMP image reads, and wide or ANSI `CF_HDROP` file
  paths.
- Linux X11 read-only support through pure-Rust `x11rb`: text (UTF-8 or
  Latin-1, including `TARGETS`-refused fallback requests) and image reads,
  including `INCR` transfers and a shared 2 second operation deadline. X11
  reads use the local Unix socket or a deadline-bounded `localhost`/IP-literal
  TCP connection; remote hostnames are not resolved. `set_text/1` and
  `get_file_paths/0` return `{:error, :unsupported}`.
- Precompiled Rustler NIF artifacts for macOS (arm64, x86_64), Windows (x64,
  arm64) and Linux X11 (x86_64, aarch64; GNU and musl), with opt-in source
  builds via `NATIVE_CLIPBOARD_BUILD=1` or
  `config :native_clipboard, build_from_source: true`.
- Input validation and limits: `set_text/1` rejects invalid UTF-8 and embedded
  NUL bytes with `{:error, {:invalid_text, :input}}`, and every clipboard value
  is capped at 50 MiB (`{:error, :too_large}`).

### Security

- The library never invokes shell commands, writes temporary files, or accesses
  the network. Clipboard contents stay in memory and are never logged.

### Compatibility

- Requires Elixir 1.20+.
- Native support on macOS (arm64, x86_64), Windows (x64, arm64), and Linux X11
  (x86_64, aarch64; GNU and musl).
- Wayland sessions and headless Linux report `platform: :unsupported` and
  `backend: :unavailable`. The library is native-only; command-line tools or
  OSC 52 fallback belong to the consumer.
