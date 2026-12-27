if match?({:unix, :linux}, :os.type()) do
  defmodule NativeClipboard.LinuxIntegrationTest do
    use ExUnit.Case, async: false

    @moduletag :integration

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

    test "reports a stale DISPLAY as an X11 connection error" do
      script =
        "IO.puts(\"RESULT:\" <> Base.encode64(:erlang.term_to_binary(NativeClipboard.get_text())))"

      {output, status} =
        System.cmd(
          System.find_executable("mix"),
          ["run", "--no-compile", "--no-start", "-e", script],
          cd: File.cwd!(),
          env: [
            {"MIX_ENV", "test"},
            {"DISPLAY", ":99999"},
            {"WAYLAND_DISPLAY", nil},
            {"XDG_SESSION_TYPE", "x11"}
          ],
          stderr_to_stdout: true
        )

      assert status == 0, "mix run failed: #{output}"

      line =
        output
        |> String.split("\n")
        |> Enum.find(&String.starts_with?(&1, "RESULT:"))

      assert line, "mix run output missing RESULT: #{output}"

      result =
        line
        |> String.trim_leading("RESULT:")
        |> String.trim()
        |> Base.decode64!()
        |> :erlang.binary_to_term()

      assert {:error, {:os_error, {:x11_connect, _}}} = result
    end

    test "reports unsupported operations" do
      assert {:error, :unsupported} = NativeClipboard.set_text("x")
      assert {:error, :unsupported} = NativeClipboard.get_file_paths()
    end

    defp seed_text(text) do
      path = temp_path("txt")
      File.write!(path, text)
      on_exit(fn -> File.rm(path) end)

      seed_clipboard_file(path, nil)
    end

    defp seed_clipboard_file(path, type) do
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
      Process.sleep(200)
    end

    defp clear_clipboard do
      System.cmd("pkill", ["-x", "xclip"], stderr_to_stdout: true)
      Process.sleep(100)
    end

    defp temp_path(ext) do
      Path.join(
        System.tmp_dir!(),
        "native_clipboard_#{System.unique_integer([:positive])}.#{ext}"
      )
    end
  end
end
