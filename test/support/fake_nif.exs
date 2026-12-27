defmodule NativeClipboard.FakeNIF do
  def get_text, do: {:ok, "hello"}
  def set_text(_text), do: :ok
  def get_image, do: {:ok, {<<1, 2, 3>>, "image/png"}}
  def get_file_paths, do: {:ok, ["/tmp/a"]}
end

defmodule NativeClipboard.FakePartialNIF do
  def get_text, do: {:ok, "hello"}
end
