defmodule NativeClipboard.FakeNIF do
  def get_text(_display), do: {:ok, "hello"}
  def set_text(_text, _display), do: :ok
  def get_image(_display), do: {:ok, {<<1, 2, 3>>, "image/png"}}
  def get_file_paths(_display), do: {:ok, ["/tmp/a"]}
end

defmodule NativeClipboard.FakePartialNIF do
  def get_text(_display), do: {:ok, "hello"}
end

defmodule NativeClipboard.StaleNIF do
  def get_text(_display), do: :erlang.nif_error(:nif_not_loaded)
  def set_text(_text, _display), do: :erlang.nif_error(:nif_not_loaded)
  def get_image(_display), do: :erlang.nif_error(:nif_not_loaded)
  def get_file_paths(_display), do: :erlang.nif_error(:nif_not_loaded)
end
