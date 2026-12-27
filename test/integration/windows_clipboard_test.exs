if match?({:win32, _}, :os.type()) do
  defmodule NativeClipboard.WindowsIntegrationTest do
    use ExUnit.Case, async: false

    @moduletag :integration

    @png Base.decode64!(
           "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII="
         )

    test "text round trip and empty text" do
      assert :ok = NativeClipboard.set_text("native_clipboard test")
      assert {:ok, "native_clipboard test"} = NativeClipboard.get_text()

      assert :ok = NativeClipboard.set_text("")
      assert {:ok, ""} = NativeClipboard.get_text()
    end

    test "empty clipboard returns nil for every getter" do
      clear_clipboard()
      assert {:ok, nil} = NativeClipboard.get_text()
      assert {:ok, nil} = NativeClipboard.get_image()
      assert {:ok, nil} = NativeClipboard.get_file_paths()
    end

    test "reads file paths copied to the clipboard" do
      path = temp_path("txt")
      File.write!(path, "x")
      on_exit(fn -> File.rm(path) end)

      run_powershell!("Set-Clipboard -Path '#{escape(path)}'")

      assert {:ok, [returned]} = NativeClipboard.get_file_paths()
      expected = path |> String.replace("/", "\\") |> String.downcase()
      assert String.downcase(returned) == expected
    end

    test "reads images copied to the clipboard" do
      path = temp_path("png")
      File.write!(path, @png)
      on_exit(fn -> File.rm(path) end)

      run_powershell!("""
      Add-Type -AssemblyName System.Windows.Forms
      Add-Type -AssemblyName System.Drawing
      $image = [System.Drawing.Image]::FromFile('#{escape(path)}')
      [System.Windows.Forms.Clipboard]::SetImage($image)
      $image.Dispose()
      """)

      assert {:ok, %{data: data, mime_type: mime_type}} = NativeClipboard.get_image()
      assert mime_type in ["image/png", "image/bmp"]
      assert png?(data) or bmp?(data)
    end

    defp clear_clipboard do
      run_powershell!("""
      Add-Type -AssemblyName System.Windows.Forms
      [System.Windows.Forms.Clipboard]::Clear()
      """)
    end

    defp png?(<<137, 80, 78, 71, 13, 10, 26, 10, _rest::binary>>), do: true
    defp png?(_data), do: false

    defp bmp?(<<"BM", _rest::binary>>), do: true
    defp bmp?(_data), do: false

    defp run_powershell!(script) do
      {output, status} =
        System.cmd(
          "powershell.exe",
          ["-NoProfile", "-Sta", "-Command", script],
          stderr_to_stdout: true
        )

      assert status == 0, "powershell failed: #{output}"
    end

    defp escape(path), do: String.replace(path, "'", "''")

    defp temp_path(ext) do
      Path.join(
        System.tmp_dir!(),
        "native_clipboard_#{System.unique_integer([:positive])}.#{ext}"
      )
    end
  end
end
