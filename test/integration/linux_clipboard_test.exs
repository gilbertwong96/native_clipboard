if match?({:unix, :linux}, :os.type()) do
  defmodule NativeClipboard.LinuxIntegrationTest do
    use ExUnit.Case, async: false

    @moduletag :integration

    @seed_timeout_ms 10_000
    @poll_interval_ms 25
    @probe_timeout_seconds 2

    @png Base.decode64!(
           "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
         )

    test "reads text from the clipboard" do
      seed_text("hello")

      assert {:ok, "hello"} = NativeClipboard.get_text()
    end

    test "reads an empty clipboard" do
      clear_clipboard()

      assert NativeClipboard.get_text() in [{:ok, ""}, {:ok, nil}]
      assert {:ok, nil} = NativeClipboard.get_image()
    end

    test "reads PNG clipboard data" do
      path = temp_path("png")
      File.write!(path, @png)
      on_exit(fn -> File.rm(path) end)

      seed_clipboard_file(path, "image/png")

      assert {:ok, %{data: data, mime_type: "image/png"}} = NativeClipboard.get_image()
      assert binary_part(data, 0, 8) == <<137, 80, 78, 71, 13, 10, 26, 10>>
    end

    test "reads text larger than the largest property chunk" do
      large_text = String.duplicate("native_clipboard ", 128 * 1024)
      seed_text(large_text)

      assert {:ok, ^large_text} = NativeClipboard.get_text()
    end

    test "reads Latin-1 STRING when the owner refuses TARGETS" do
      helper = compile_owner_helper()
      start_owner(helper, "STRING", <<99, 97, 102, 233>>, "refuse-targets")

      assert {:ok, "café"} = NativeClipboard.get_text()
    end

    test "decodes Latin-1 text/plain payloads" do
      helper = compile_owner_helper()
      start_owner(helper, "text/plain", <<99, 97, 102, 233>>, "serve-targets")

      assert {:ok, "café"} = NativeClipboard.get_text()
    end

    test "reports a stale DISPLAY as an X11 connection error" do
      put_env("WAYLAND_DISPLAY", nil)
      put_env("XDG_SESSION_TYPE", "x11")
      put_env("DISPLAY", ":99999")

      assert {:error, {:os_error, {:x11_connect, _}}} = NativeClipboard.get_text()
    end

    test "reports unsupported operations" do
      assert {:error, :unsupported} = NativeClipboard.set_text("x")
      assert {:error, :unsupported} = NativeClipboard.get_file_paths()
    end

    defp compile_owner_helper do
      source = Path.expand("../support/x11_clipboard_owner.c", __DIR__)

      output =
        Path.join(
          System.tmp_dir!(),
          "native_clipboard_x11_owner_#{System.unique_integer([:positive])}"
        )

      {log, status} = System.cmd("cc", [source, "-o", output, "-lX11"], stderr_to_stdout: true)
      assert status == 0, "failed to compile X11 owner helper: #{log}"
      on_exit(fn -> File.rm(output) end)
      output
    end

    defp start_owner(helper, target, data, mode) do
      data_path = temp_path("bin")
      File.write!(data_path, data)
      on_exit(fn -> File.rm(data_path) end)

      port =
        Port.open(
          {:spawn_executable, helper},
          [:binary, :exit_status, :stderr_to_stdout, args: [target, data_path, mode]]
        )

      assert_receive {^port, {:data, "READY\n"}}, 5_000

      on_exit(fn ->
        System.cmd("pkill", ["-f", helper], stderr_to_stdout: true)
        if Port.info(port), do: Port.close(port)
        wait_until(fn -> not process_running?(helper) end, "owner helper to stop")
      end)

      port
    end

    defp seed_text(text) do
      path = temp_path("txt")
      File.write!(path, text)
      on_exit(fn -> File.rm(path) end)

      seed_clipboard_file(path, nil)
    end

    defp seed_clipboard_file(path, type) do
      clear_xclip()
      on_exit(fn -> clear_xclip() end)

      script = """
      if [ -n "$2" ]; then
        xclip -selection clipboard -t "$2" < "$1" >/dev/null 2>&1 &
      else
        xclip -selection clipboard < "$1" >/dev/null 2>&1 &
      fi
      """

      {output, status} =
        System.cmd("sh", ["-c", script, "sh", path, type || ""], stderr_to_stdout: true)

      assert status == 0, "xclip failed: #{output}"

      expected = File.read!(path)
      wait_until(fn -> clipboard_serves?(type, expected) end, "xclip to serve #{type || "text"}")
    end

    defp clear_clipboard do
      clear_xclip()
      System.cmd("pkill", ["-f", "native_clipboard_x11_owner"], stderr_to_stdout: true)
      wait_until(fn -> clipboard_empty?() end, "clipboard to be empty")
    end

    defp clear_xclip do
      System.cmd("pkill", ["-x", "xclip"], stderr_to_stdout: true)
    end

    defp clipboard_serves?(nil, expected), do: xclip_output(["-out"]) == {:ok, expected}

    defp clipboard_serves?(type, expected) do
      xclip_output(["-target", type, "-out"]) == {:ok, expected}
    end

    defp clipboard_empty? do
      NativeClipboard.get_image() == {:ok, nil} and
        NativeClipboard.get_text() in [{:ok, ""}, {:ok, nil}]
    end

    defp xclip_output(args) do
      timeout = Integer.to_string(@probe_timeout_seconds)
      command_args = ["-selection", "clipboard" | args]

      case System.cmd("timeout", [timeout, "xclip" | command_args], stderr_to_stdout: true) do
        {output, 0} -> {:ok, output}
        _error -> :error
      end
    end

    defp process_running?(pattern) do
      case System.cmd("pgrep", ["-f", pattern], stderr_to_stdout: true) do
        {_output, 0} -> true
        _not_running -> false
      end
    end

    defp wait_until(condition, description) do
      deadline = System.monotonic_time(:millisecond) + @seed_timeout_ms
      do_wait_until(condition, description, deadline)
    end

    defp do_wait_until(condition, description, deadline) do
      cond do
        condition.() ->
          :ok

        System.monotonic_time(:millisecond) >= deadline ->
          flunk("timed out waiting for #{description}")

        true ->
          Process.sleep(@poll_interval_ms)
          do_wait_until(condition, description, deadline)
      end
    end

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

    defp temp_path(ext) do
      Path.join(
        System.tmp_dir!(),
        "native_clipboard_#{System.unique_integer([:positive])}.#{ext}"
      )
    end
  end
end
