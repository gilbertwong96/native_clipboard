defmodule NativeClipboard.FakeBackend do
  @behaviour NativeClipboard.Backend

  @impl true
  def capabilities, do: Application.fetch_env!(:native_clipboard, :fake_capabilities)

  @impl true
  def get_text, do: Application.fetch_env!(:native_clipboard, :fake_get_text)

  @impl true
  def set_text(_text), do: Application.fetch_env!(:native_clipboard, :fake_set_text)

  @impl true
  def get_image, do: Application.fetch_env!(:native_clipboard, :fake_get_image)

  @impl true
  def get_file_paths, do: Application.fetch_env!(:native_clipboard, :fake_get_file_paths)
end
