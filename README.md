# NativeClipboard

[![CI](https://github.com/gilbertwong96/native_clipboard/actions/workflows/ci.yml/badge.svg)](https://github.com/gilbertwong96/native_clipboard/actions/workflows/ci.yml)
[![codecov](https://codecov.io/gh/gilbertwong96/native_clipboard/graph/badge.svg)](https://codecov.io/gh/gilbertwong96/native_clipboard)
[![Elixir](https://img.shields.io/badge/elixir-1.20+-purple.svg)](https://elixir-lang.org)
[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](https://opensource.org/licenses/MIT)
[![Hex.pm](https://img.shields.io/hexpm/v/native_clipboard.svg)](https://hex.pm/packages/native_clipboard)

Native OS clipboard access for Elixir through a precompiled Rustler NIF.

`native_clipboard` reads and writes the real system clipboard (text, images,
and file paths) without spawning `pbcopy`, `xclip`, or PowerShell. Every
clipboard operation returns a deterministic result tuple, and no public
function raises because the native library is missing or an operation is
unsupported on the current platform.

## Installation

Add `native_clipboard` to your dependencies in `mix.exs`:

```elixir
def deps do
  [
    {:native_clipboard, "~> 0.1.0"}
  ]
end
```

Requires Elixir `~> 1.20`. Precompiled NIFs are downloaded at compile time for
the targets listed under [Platform support](#platform-support), so no Rust
toolchain is needed on those targets.

## Usage

On macOS, a full session looks like this:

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

iex> NativeClipboard.get_file_paths()
{:ok, ["/Users/me/notes.txt"]}
```

Check `NativeClipboard.capabilities/0` (or `available?/0`) before relying on
the native path: it is a cheap environment check that reports which operations
this runtime supports and never opens an X11 connection. A stale `DISPLAY`
therefore still reports `:linux_x11` there and fails later with
`{:error, {:os_error, {:x11_connect, code}}}`.

Result semantics:

- `{:ok, value}`: the OS clipboard was accessed. Getters read their own
  clipboard type independently, so a clipboard can hold text, an image, and a
  file list at the same time.
- `{:ok, nil}`: the clipboard holds no value of the requested kind. It is not
  an error; empty text is `{:ok, ""}`.
- `{:error, :unavailable}`: no native backend is usable on this runtime
  (missing NIF, unsupported OS/architecture, Wayland or headless Linux).
- `{:error, :unsupported}`: the NIF is loaded but the operation is not
  implemented on this platform (for example `set_text/1` on Linux X11).
- `{:error, :too_large}`: a value exceeded the 50 MiB per-value cap.
- `{:error, :timeout}`: the 2 s X11 read deadline expired.
- `{:error, {:os_error, {step, code}}}`: the OS reported error `code` at
  `step`; neither field carries clipboard data.
- `{:error, {:invalid_text, :input | :clipboard}}`: text was not valid
  UTF-8/UTF-16, either on input (`set_text/1` also rejects embedded NUL bytes)
  or in the clipboard. Error terms never include clipboard contents.

`set_text/1` validates UTF-8 and rejects embedded NUL bytes with
`{:error, {:invalid_text, :input}}` before touching the backend. `get_image/0`
returns image bytes with an accurate MIME type: PNG on macOS, PNG or BMP on
Windows, and the most-preferred supported image type offered on Linux X11. It
does not transcode arbitrary formats: macOS converts TIFF pasteboard data to
PNG and Windows returns a DIB as BMP, so callers that need a specific format
should convert the bytes themselves.

## Platform support

| Platform | `get_text` | `set_text` | `get_image` | `get_file_paths` | Notes |
| --- | --- | --- | --- | --- | --- |
| macOS | Yes | Yes | Yes | Yes | `NSPasteboard`; TIFF converted to PNG; Finder file URLs |
| Windows | Yes | Yes | Yes | Yes | `CF_UNICODETEXT`; PNG preferred, DIB returned as BMP; `CF_HDROP` file paths |
| Linux / X11 | Yes | No | Yes | No | Requires `DISPLAY`; 50 MiB cap; 2 s bounded read; no `text/uri-list` file paths in v1 |
| Linux / Wayland | No | No | No | No | Native backend reports unavailable; consumers use `wl-paste`/`wl-copy` |
| Other/unsupported | No | No | No | No | NIF unavailable; calls return `{:error, :unavailable}` |

Precompiled targets: `aarch64-apple-darwin`, `x86_64-apple-darwin`,
`x86_64-pc-windows-msvc`, `aarch64-pc-windows-msvc`,
`x86_64-unknown-linux-gnu`, `x86_64-unknown-linux-musl`,
`aarch64-unknown-linux-gnu`, `aarch64-unknown-linux-musl`.

Linux support is X11 read-only: X11 clipboard writes require a process to keep
selection ownership after the call returns, and Wayland clipboard protocols are
not implemented in v1. Wayland sessions (even when XWayland sets `DISPLAY`)
and headless Linux report `platform: :unsupported`, `backend: :unavailable`,
and `false` for every capability boolean.

X11 reads connect through the local Unix socket, or through a deadline-bounded
TCP connection when `DISPLAY` is `localhost` or an IP literal. Remote hostnames
are not resolved, so `DISPLAY=host:0` fails with an X11 connection error rather
than blocking on DNS.

## Source builds

Precompiled artifacts cover the targets listed above. To compile the NIF from
source instead, opt in either with the environment variable:

```bash
NATIVE_CLIPBOARD_BUILD=1 mix deps.compile native_clipboard --force
```

or with configuration:

```elixir
config :native_clipboard, build_from_source: true
```

Source builds require a Rust toolchain (stable) and the `:rustler` package
available in the dependency tree - it is declared as an optional dependency of
`native_clipboard`, so add `{:rustler, ">= 0.0.0"}` to your own deps when
building from source. Compiling this repository in `:dev` and `:test` builds
from source by default (`config/config.exs`), so development requires Rust.

## Releasing

Push a `vX.Y.Z` tag to trigger `.github/workflows/release.yml`, which builds the
precompiled NIFs, creates the GitHub Release with notes from `CHANGELOG.md`, and
generates `checksum-Elixir.NativeClipboard.NIF.exs`. After the workflow succeeds,
fetch the checksum and publish the package (and docs):

```sh
scripts/fetch_release_checksum.sh
mix hex.publish
```

The script requires `gh` authentication and checks that the downloaded checksum
covers all eight precompiled targets. `mix hex.publish` builds docs in `:dev`,
which needs a Rust toolchain because this repository builds the NIF from source
in dev.

## Development

```sh
mix deps.get
mix ci
```

`mix ci` runs the full quality gate: compile with warnings as errors, Elixir
formatting, `cargo fmt --check`, Elixir tests with a 90% coverage threshold,
Rust tests, `cargo clippy` for the host plus the Linux and Windows cross
targets, Credo, Dialyzer, ExDNA, Reach, and spec_lint. Run it before pushing.
CI runs the same checks on Linux plus docs build, coverage upload, and
OS-specific integration tests.

Cross-target clippy requires the `x86_64-unknown-linux-gnu` and
`x86_64-pc-windows-msvc` Rust targets (`rustup target add ...`). Run the
OS-specific integration suites separately with `NATIVE_CLIPBOARD_INTEGRATION=1`
(as in `.github/workflows/ci.yml`).

## License

MIT
