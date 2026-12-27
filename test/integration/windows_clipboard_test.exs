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

    test "reads a zero-size CF_UNICODETEXT HGLOBAL as empty text" do
      run_powershell!("""
      #{raw_clipboard_csharp()}
      [NativeClipboardRaw]::Set(13, [byte[]]@())
      """)

      assert {:ok, ""} = NativeClipboard.get_text()
    end

    test "ignores an empty PNG format and falls back to DIB" do
      run_powershell!("""
      #{raw_clipboard_csharp()}
      $dib = New-Object byte[] 44
      [BitConverter]::GetBytes([uint32]40).CopyTo($dib, 0)
      [BitConverter]::GetBytes([int32]1).CopyTo($dib, 4)
      [BitConverter]::GetBytes([int32]1).CopyTo($dib, 8)
      [BitConverter]::GetBytes([uint16]1).CopyTo($dib, 12)
      [BitConverter]::GetBytes([uint16]24).CopyTo($dib, 14)
      $png = [NativeClipboardRaw]::Register('PNG')
      [NativeClipboardRaw]::SetTwo($png, [byte[]]@(), 8, $dib)
      """)

      assert {:ok, %{data: data, mime_type: "image/bmp"}} = NativeClipboard.get_image()
      assert bmp?(data)
    end

    test "falls back to CF_DIB when CF_DIBV5 cannot be converted" do
      run_powershell!("""
      #{raw_clipboard_csharp()}
      $bad = New-Object byte[] 12
      $dib = New-Object byte[] 44
      [BitConverter]::GetBytes([uint32]40).CopyTo($dib, 0)
      [BitConverter]::GetBytes([int32]1).CopyTo($dib, 4)
      [BitConverter]::GetBytes([int32]1).CopyTo($dib, 8)
      [BitConverter]::GetBytes([uint16]1).CopyTo($dib, 12)
      [BitConverter]::GetBytes([uint16]24).CopyTo($dib, 14)
      [NativeClipboardRaw]::SetTwo(17, $bad, 8, $dib)
      """)

      assert {:ok, %{data: data, mime_type: "image/bmp"}} = NativeClipboard.get_image()
      assert bmp?(data)
    end

    test "reads ANSI file paths copied to the clipboard" do
      path = temp_path("txt")
      ansi_path = String.replace(path, "/", "\\")
      File.write!(path, "x")
      on_exit(fn -> File.rm(path) end)

      run_powershell!("""
      #{raw_clipboard_csharp()}
      $path = [System.Text.Encoding]::ASCII.GetBytes('#{escape(ansi_path)}')
      $data = New-Object byte[] (20 + $path.Length + 2)
      [BitConverter]::GetBytes([uint32]20).CopyTo($data, 0)
      [BitConverter]::GetBytes([uint32]0).CopyTo($data, 16)
      $path.CopyTo($data, 20)
      [NativeClipboardRaw]::Set(15, $data)
      """)

      assert {:ok, [returned]} = NativeClipboard.get_file_paths()
      assert String.downcase(returned) == String.downcase(ansi_path)
    end

    test "reads raw PNG clipboard data" do
      path = temp_path("png")
      File.write!(path, @png)
      on_exit(fn -> File.rm(path) end)

      run_powershell!("""
      #{raw_clipboard_csharp()}
      $bytes = [System.IO.File]::ReadAllBytes('#{escape(path)}')
      [NativeClipboardRaw]::SetRaw('PNG', $bytes)
      """)

      assert {:ok, %{data: data, mime_type: "image/png"}} = NativeClipboard.get_image()
      assert data == @png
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

    defp raw_clipboard_csharp do
      """
      Add-Type @"
      using System;
      using System.Runtime.InteropServices;
      public static class NativeClipboardRaw {
        [DllImport("user32.dll", SetLastError=true)] static extern bool OpenClipboard(IntPtr hWndNewOwner);
        [DllImport("user32.dll", SetLastError=true)] static extern bool EmptyClipboard();
        [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr GlobalAlloc(uint uFlags, UIntPtr dwBytes);
        [DllImport("kernel32.dll", SetLastError=true)] static extern IntPtr GlobalLock(IntPtr hMem);
        [DllImport("kernel32.dll", SetLastError=true)] static extern bool GlobalUnlock(IntPtr hMem);
        [DllImport("user32.dll", SetLastError=true)] static extern IntPtr SetClipboardData(uint uFormat, IntPtr hMem);
        [DllImport("user32.dll", SetLastError=true)] static extern bool CloseClipboard();
        [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)] static extern uint RegisterClipboardFormat(string lpszFormat);
        static IntPtr Alloc(byte[] data) {
          IntPtr h = GlobalAlloc(0x0002, (UIntPtr)data.Length);
          if (h == IntPtr.Zero) throw new Exception("GlobalAlloc failed");
          if (data.Length > 0) {
            IntPtr p = GlobalLock(h);
            if (p == IntPtr.Zero) throw new Exception("GlobalLock failed");
            Marshal.Copy(data, 0, p, data.Length);
            GlobalUnlock(h);
          }
          return h;
        }
        public static uint Register(string format) {
          return RegisterClipboardFormat(format);
        }
        public static void Set(uint format, byte[] data) {
          IntPtr h = Alloc(data);
          if (!OpenClipboard(IntPtr.Zero)) throw new Exception("OpenClipboard failed");
          EmptyClipboard();
          if (SetClipboardData(format, h) == IntPtr.Zero) { CloseClipboard(); throw new Exception("SetClipboardData failed"); }
          CloseClipboard();
        }
        public static void SetTwo(uint format1, byte[] data1, uint format2, byte[] data2) {
          IntPtr h1 = Alloc(data1);
          IntPtr h2 = Alloc(data2);
          if (!OpenClipboard(IntPtr.Zero)) throw new Exception("OpenClipboard failed");
          EmptyClipboard();
          if (SetClipboardData(format1, h1) == IntPtr.Zero) { CloseClipboard(); throw new Exception("SetClipboardData failed"); }
          if (SetClipboardData(format2, h2) == IntPtr.Zero) { CloseClipboard(); throw new Exception("SetClipboardData failed"); }
          CloseClipboard();
        }
        public static void SetRaw(string format, byte[] data) {
          Set(RegisterClipboardFormat(format), data);
        }
      }
      "@
      """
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
