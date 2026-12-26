defmodule NativeClipboard.NIFTest do
  use ExUnit.Case, async: false

  test "NIF module loads" do
    assert {:module, NativeClipboard.NIF} = Code.ensure_loaded(NativeClipboard.NIF)
  end
end
