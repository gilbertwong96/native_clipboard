defmodule NativeClipboard.NIFTest do
  use ExUnit.Case, async: false

  test "NIF loads and returns tagged error tuples" do
    assert {:module, NativeClipboard.NIF} = Code.ensure_loaded(NativeClipboard.NIF)
    assert {:error, :unsupported} = NativeClipboard.NIF.get_text()
    assert {:error, :unsupported} = NativeClipboard.NIF.set_text("hello")
    assert {:error, :unsupported} = NativeClipboard.NIF.get_image()
    assert {:error, :unsupported} = NativeClipboard.NIF.get_file_paths()
  end
end
