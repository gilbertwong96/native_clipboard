defmodule NativeClipboard.Backend.NativeTest do
  use ExUnit.Case, async: false

  alias NativeClipboard.Backend.Native

  describe "platform_for/2" do
    test "detects macOS and Windows" do
      assert Native.platform_for({:unix, :darwin}, %{}) == :darwin
      assert Native.platform_for({:win32, :nt}, %{}) == :win32
    end

    test "requires DISPLAY on Linux" do
      assert Native.platform_for({:unix, :linux}, %{"DISPLAY" => ":0"}) == :linux_x11
      assert Native.platform_for({:unix, :linux}, %{}) == :unsupported
      assert Native.platform_for({:unix, :linux}, %{"DISPLAY" => ""}) == :unsupported
    end

    test "treats Wayland sessions as unsupported even when DISPLAY is set" do
      assert Native.platform_for({:unix, :linux}, %{
               "DISPLAY" => ":0",
               "WAYLAND_DISPLAY" => "wayland-0"
             }) == :unsupported

      assert Native.platform_for({:unix, :linux}, %{
               "DISPLAY" => ":0",
               "XDG_SESSION_TYPE" => "wayland"
             }) == :unsupported

      assert Native.platform_for({:unix, :linux}, %{
               "DISPLAY" => ":0",
               "XDG_SESSION_TYPE" => "x11"
             }) == :linux_x11

      assert Native.platform_for({:unix, :linux}, %{
               "DISPLAY" => ":0",
               "XDG_SESSION_TYPE" => "Wayland"
             }) == :unsupported

      assert Native.platform_for({:unix, :linux}, %{
               "DISPLAY" => ":0",
               "WAYLAND_DISPLAY" => ""
             }) == :linux_x11
    end

    test "unsupported operating systems map to :unsupported" do
      assert Native.platform_for({:unix, :freebsd}, %{"DISPLAY" => ":0"}) == :unsupported
    end
  end

  test "nif_loaded?/1 is false for a module that cannot be loaded" do
    refute Native.nif_loaded?(NativeClipboard.NonexistentNIF)
  end

  test "capabilities reflect NIF load state and platform" do
    platform = Native.platform_for(:os.type(), System.get_env())
    caps = Native.capabilities()
    assert caps.platform == platform

    if platform == :unsupported do
      assert caps.backend == :unavailable
      refute caps.get_text or caps.set_text or caps.get_image or caps.get_file_paths
    else
      assert caps.backend == :native
    end
  end

  describe "with an injected NIF" do
    setup do
      put_env("WAYLAND_DISPLAY", nil)
      put_env("XDG_SESSION_TYPE", "x11")
      put_env("DISPLAY", ":0")
      put_nif(NativeClipboard.FakeNIF)
      :ok
    end

    test "delegates operations according to platform capabilities" do
      platform = Native.platform_for(:os.type(), System.get_env())
      caps = Native.capabilities()
      assert caps.platform == platform

      case platform do
        :unsupported ->
          assert caps.backend == :unavailable
          refute caps.get_text or caps.set_text or caps.get_image or caps.get_file_paths
          assert Native.get_text() == {:error, :unavailable}

        :linux_x11 ->
          assert caps.backend == :native
          assert caps.get_text and caps.get_image
          refute caps.set_text or caps.get_file_paths
          assert Native.get_text() == {:ok, "hello"}
          assert Native.get_image() == {:ok, %{data: <<1, 2, 3>>, mime_type: "image/png"}}
          assert Native.set_text("x") == {:error, :unsupported}
          assert Native.get_file_paths() == {:error, :unsupported}

        platform when platform in [:darwin, :win32] ->
          assert caps.backend == :native
          assert caps.get_text and caps.set_text and caps.get_image and caps.get_file_paths
          assert Native.get_text() == {:ok, "hello"}
          assert Native.set_text("x") == :ok
          assert Native.get_image() == {:ok, %{data: <<1, 2, 3>>, mime_type: "image/png"}}
          assert Native.get_file_paths() == {:ok, ["/tmp/a"]}
      end
    end

    test "returns unavailable for unexported NIF operations and missing NIFs" do
      platform = Native.platform_for(:os.type(), System.get_env())

      if platform != :unsupported do
        put_nif(NativeClipboard.FakePartialNIF)
        assert {:error, :unavailable} = Native.get_image()

        put_nif(NativeClipboard.MissingNIF)
        assert %{backend: :unavailable} = Native.capabilities()
        assert Native.get_text() == {:error, :unavailable}

        put_nif(NativeClipboard.StaleNIF)
        assert Native.get_text() == {:error, :unavailable}
        assert Native.get_image() == {:error, :unavailable}

        expected =
          if platform == :linux_x11,
            do: {:error, :unsupported},
            else: {:error, :unavailable}

        assert Native.set_text("x") == expected
        assert Native.get_file_paths() == expected
      end
    end
  end

  defp put_nif(module) do
    previous = Application.get_env(:native_clipboard, :nif)
    on_exit(fn -> restore_nif(previous) end)
    Application.put_env(:native_clipboard, :nif, module)
  end

  defp restore_nif(nil), do: Application.delete_env(:native_clipboard, :nif)
  defp restore_nif(module), do: Application.put_env(:native_clipboard, :nif, module)

  defp put_env(key, value) do
    previous = System.get_env(key)
    on_exit(fn -> restore_env(key, previous) end)

    if value do
      System.put_env(key, value)
    else
      System.delete_env(key)
    end
  end

  defp restore_env(key, nil), do: System.delete_env(key)
  defp restore_env(key, value), do: System.put_env(key, value)
end
