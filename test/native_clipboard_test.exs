defmodule NativeClipboardTest do
  use ExUnit.Case, async: false

  @native_capabilities %{
    backend: :native,
    platform: :darwin,
    get_text: true,
    set_text: true,
    get_image: true,
    get_file_paths: true
  }

  @unavailable_capabilities %{
    backend: :unavailable,
    platform: :unsupported,
    get_text: false,
    set_text: false,
    get_image: false,
    get_file_paths: false
  }

  @env_keys [
    :backend,
    :fake_capabilities,
    :fake_get_text,
    :fake_set_text,
    :fake_get_image,
    :fake_get_file_paths
  ]

  setup do
    Application.put_env(:native_clipboard, :backend, NativeClipboard.FakeBackend)
    Application.put_env(:native_clipboard, :fake_capabilities, @native_capabilities)
    Application.put_env(:native_clipboard, :fake_get_text, {:ok, "hello"})
    Application.put_env(:native_clipboard, :fake_set_text, :ok)

    Application.put_env(
      :native_clipboard,
      :fake_get_image,
      {:ok, %{data: <<1, 2, 3>>, mime_type: "image/png"}}
    )

    Application.put_env(:native_clipboard, :fake_get_file_paths, {:ok, ["/tmp/a", "/tmp/b"]})

    on_exit(fn -> Enum.each(@env_keys, &Application.delete_env(:native_clipboard, &1)) end)
  end

  test "capabilities/0 delegates to the configured backend" do
    assert NativeClipboard.capabilities() == @native_capabilities
  end

  test "available?/0 is true when backend is :native" do
    assert NativeClipboard.available?()
  end

  test "available?/0 is false when backend is :unavailable" do
    Application.put_env(:native_clipboard, :fake_capabilities, @unavailable_capabilities)
    refute NativeClipboard.available?()
  end

  test "get_text/0 returns the backend value" do
    assert NativeClipboard.get_text() == {:ok, "hello"}
  end

  test "get_text/0 passes {:ok, nil} through" do
    Application.put_env(:native_clipboard, :fake_get_text, {:ok, nil})
    assert NativeClipboard.get_text() == {:ok, nil}
  end

  test "get_text/0 passes errors through unchanged" do
    Application.put_env(
      :native_clipboard,
      :fake_get_text,
      {:error, {:os_error, {:x11_connect, 111}}}
    )

    assert NativeClipboard.get_text() == {:error, {:os_error, {:x11_connect, 111}}}
  end

  test "set_text/1 delegates valid text" do
    assert NativeClipboard.set_text("hello") == :ok
  end

  test "set_text/1 rejects invalid UTF-8 without calling the backend" do
    Application.put_env(:native_clipboard, :fake_set_text, :backend_was_called)

    assert NativeClipboard.set_text(<<0xFF, 0xFE>>) == {:error, {:invalid_text, :input}}
  end

  test "set_text/1 rejects embedded NUL without calling the backend" do
    Application.put_env(:native_clipboard, :fake_set_text, :backend_was_called)

    assert NativeClipboard.set_text("a\0b") == {:error, {:invalid_text, :input}}
  end

  test "set_text/1 raises FunctionClauseError for non-binary input" do
    # apply/3 keeps the literal out of the type checker, which otherwise warns
    # about passing an integer where the spec expects a binary.
    assert_raise FunctionClauseError, fn -> apply(NativeClipboard, :set_text, [123]) end
  end

  test "get_image/0 returns the backend map" do
    assert NativeClipboard.get_image() == {:ok, %{data: <<1, 2, 3>>, mime_type: "image/png"}}
  end

  test "get_file_paths/0 returns the backend list" do
    assert NativeClipboard.get_file_paths() == {:ok, ["/tmp/a", "/tmp/b"]}
  end
end
