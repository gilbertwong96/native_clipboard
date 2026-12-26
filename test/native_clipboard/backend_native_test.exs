defmodule NativeClipboard.Backend.NativeTest do
  use ExUnit.Case, async: true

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
end
