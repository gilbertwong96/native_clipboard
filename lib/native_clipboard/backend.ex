defmodule NativeClipboard.Backend do
  @moduledoc false

  @callback capabilities() :: NativeClipboard.capabilities()
  @callback get_text() :: {:ok, String.t() | nil} | {:error, NativeClipboard.error()}
  @callback set_text(String.t()) :: :ok | {:error, NativeClipboard.error()}
  @callback get_image() ::
              {:ok, NativeClipboard.image() | nil} | {:error, NativeClipboard.error()}
  @callback get_file_paths() :: {:ok, [String.t()] | nil} | {:error, NativeClipboard.error()}
end
