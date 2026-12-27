defmodule NativeClipboard.NIF do
  @moduledoc false
  @version Mix.Project.config()[:version]

  use RustlerPrecompiled,
    otp_app: :native_clipboard,
    crate: "native_clipboard_nif",
    base_url: "https://github.com/gilbertwong96/native_clipboard/releases/download/v#{@version}",
    version: @version,
    targets: [
      "aarch64-apple-darwin",
      "x86_64-apple-darwin",
      "x86_64-pc-windows-msvc",
      "aarch64-pc-windows-msvc",
      "x86_64-unknown-linux-gnu",
      "x86_64-unknown-linux-musl",
      "aarch64-unknown-linux-gnu",
      "aarch64-unknown-linux-musl"
    ],
    force_build:
      System.get_env("NATIVE_CLIPBOARD_BUILD") == "1" or
        Application.compile_env(:native_clipboard, :build_from_source, false)

  def get_text(_display), do: :erlang.nif_error(:nif_not_loaded)
  def set_text(_text, _display), do: :erlang.nif_error(:nif_not_loaded)
  def get_image(_display), do: :erlang.nif_error(:nif_not_loaded)
  def get_file_paths(_display), do: :erlang.nif_error(:nif_not_loaded)
end
