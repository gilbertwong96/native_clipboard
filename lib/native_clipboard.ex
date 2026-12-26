defmodule NativeClipboard do
  @moduledoc """
  Reads and writes the OS clipboard through a precompiled Rust NIF.

  Supported platforms are macOS and Windows (text, images, and file paths) and
  Linux X11 (text and images, read-only). On any other runtime every call
  returns `{:error, :unavailable}` or `{:error, :unsupported}`; choosing a
  fallback is the consumer's decision, not this library's.

  Use `capabilities/0` (or `available?/0`) to check up front whether a native
  path exists and which operations it supports.

  Values read from the clipboard are returned as `{:ok, value}`, with
  `{:ok, nil}` meaning the clipboard holds no value of that kind. Errors never
  include clipboard contents.
  """

  @typedoc "Whether a native backend can be used on this runtime."
  @type backend_name :: :native | :unavailable

  @typedoc "The native backend selected for this runtime, not the host OS."
  @type platform :: :darwin | :win32 | :linux_x11 | :unsupported

  @typedoc "Machine-readable capabilities of the current runtime."
  @type capabilities :: %{
          backend: backend_name(),
          platform: platform(),
          get_text: boolean(),
          set_text: boolean(),
          get_image: boolean(),
          get_file_paths: boolean()
        }

  @typedoc "Errors returned by all functions in this module."
  @type error ::
          :unavailable
          | :unsupported
          | :timeout
          | :too_large
          | {:os_error, {step :: atom(), code :: integer()}}
          | {:invalid_text, :input | :clipboard}

  @typedoc "Image bytes in the format exposed by the OS implementation."
  @type image :: %{
          data: binary(),
          mime_type: String.t()
        }

  @doc """
  Returns whether a native backend is usable on this runtime.

  Equivalent to `capabilities().backend == :native`.
  """
  @spec available?() :: boolean()
  def available?, do: capabilities().backend == :native

  @doc """
  Returns the capabilities of the current runtime.

  This is the recommended check for a consumer choosing between a native path
  and its own fallback; the fallback itself belongs to the consumer.

  The check is cheap: it inspects the OS, `DISPLAY`/Wayland environment
  variables, and whether the NIF is loaded, and never opens an X11
  connection. Consequently a stale `DISPLAY` still reports `:linux_x11` here
  and fails later with an `{:os_error, {step, code}}` return.
  """
  @spec capabilities() :: capabilities()
  def capabilities, do: backend().capabilities()

  @doc """
  Reads text from the clipboard.

  Returns `{:ok, nil}` when the clipboard holds no text. Empty text is
  `{:ok, ""}`, which is distinct from the absence of text.
  """
  @spec get_text() :: {:ok, String.t() | nil} | {:error, error()}
  def get_text, do: backend().get_text()

  @doc """
  Writes `text` to the clipboard.

  `text` must be a valid UTF-8 binary without embedded NUL bytes; otherwise
  `{:error, {:invalid_text, :input}}` is returned and the clipboard is left
  untouched.
  """
  @spec set_text(String.t()) :: :ok | {:error, error()}
  def set_text(text) when is_binary(text) do
    if String.valid?(text) and not String.contains?(text, <<0>>) do
      backend().set_text(text)
    else
      {:error, {:invalid_text, :input}}
    end
  end

  @doc """
  Reads an image from the clipboard.

  Returns `{:ok, nil}` when the clipboard holds no supported image.
  """
  @spec get_image() :: {:ok, image() | nil} | {:error, error()}
  def get_image, do: backend().get_image()

  @doc """
  Reads file paths from the clipboard.

  Returns `{:ok, nil}` when the clipboard holds no file paths.
  """
  @spec get_file_paths() :: {:ok, [String.t()] | nil} | {:error, error()}
  def get_file_paths, do: backend().get_file_paths()

  defp backend,
    do: Application.get_env(:native_clipboard, :backend, NativeClipboard.Backend.Native)
end
