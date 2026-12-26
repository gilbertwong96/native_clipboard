if :os.type() == {:unix, :darwin} do
  defmodule NativeClipboard.MacOSIntegrationTest do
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
      run_jxa("ObjC.import('AppKit'); $.NSPasteboard.generalPasteboard.clearContents;")
      assert {:ok, nil} = NativeClipboard.get_text()
      assert {:ok, nil} = NativeClipboard.get_image()
      assert {:ok, nil} = NativeClipboard.get_file_paths()
    end

    test "reads PNG clipboard data" do
      path = temp_path("png")
      File.write!(path, @png)
      on_exit(fn -> File.rm(path) end)

      run_jxa("""
      ObjC.import('AppKit');
      var pb = $.NSPasteboard.generalPasteboard;
      pb.clearContents;
      pb.setDataForType($.NSData.dataWithContentsOfFile('#{path}'), $.NSPasteboardTypePNG);
      """)

      assert {:ok, %{data: data, mime_type: "image/png"}} = NativeClipboard.get_image()
      assert binary_part(data, 0, 8) == <<137, 80, 78, 71, 13, 10, 26, 10>>
    end

    test "converts TIFF clipboard data to PNG" do
      png_path = temp_path("png")
      tiff_path = temp_path("tiff")
      File.write!(png_path, @png)
      on_exit(fn -> File.rm(png_path) end)
      on_exit(fn -> File.rm(tiff_path) end)
      {_, 0} = System.cmd("sips", ["-s", "format", "tiff", png_path, "--out", tiff_path])

      run_jxa("""
      ObjC.import('AppKit');
      var pb = $.NSPasteboard.generalPasteboard;
      pb.clearContents;
      pb.setDataForType($.NSData.dataWithContentsOfFile('#{tiff_path}'), $.NSPasteboardTypeTIFF);
      """)

      assert {:ok, %{data: data, mime_type: "image/png"}} = NativeClipboard.get_image()
      assert binary_part(data, 0, 8) == <<137, 80, 78, 71, 13, 10, 26, 10>>
    end

    test "reads file URLs independently from text" do
      path = temp_path("txt")
      File.write!(path, "x")
      on_exit(fn -> File.rm(path) end)

      run_jxa("""
      ObjC.import('AppKit');
      var pb = $.NSPasteboard.generalPasteboard;
      pb.clearContents;
      pb.writeObjects($.NSArray.arrayWithObject($.NSURL.fileURLWithPath('#{path}')));
      pb.setStringForType('hello', $.NSPasteboardTypeString);
      """)

      assert {:ok, [^path]} = NativeClipboard.get_file_paths()
      assert {:ok, "hello"} = NativeClipboard.get_text()
    end

    defp run_jxa(script) do
      {output, status} =
        System.cmd("osascript", ["-l", "JavaScript", "-e", script], stderr_to_stdout: true)

      assert status == 0, "osascript failed: #{output}"
    end

    defp temp_path(ext) do
      Path.join(
        System.tmp_dir!(),
        "native_clipboard_#{System.unique_integer([:positive])}.#{ext}"
      )
    end
  end
end
