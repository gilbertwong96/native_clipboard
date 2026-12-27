# Extracts a CHANGELOG.md version section body for a GitHub Release, unwrapping
# soft-wrapped Markdown paragraphs so GitHub does not render mid-paragraph
# line breaks.
#
# Usage: elixir scripts/release_notes.exs <tag> [output_path]

defmodule NativeClipboard.ReleaseNotes do
  @moduledoc false

  def run([tag | rest]) do
    version = String.trim_leading(tag, "v")
    output = List.first(rest)
    lines = File.read!("CHANGELOG.md") |> String.split("\n")

    start_index =
      lines
      |> Enum.find_index(fn line ->
        line == "## #{version}" or String.starts_with?(line, "## #{version} - ")
      end)
      |> case do
        nil -> raise "CHANGELOG.md has no section for version #{version}"
        index -> index
      end

    body =
      lines
      |> Enum.drop(start_index + 1)
      |> Enum.take_while(&(not String.starts_with?(&1, "## ")))
      |> Enum.drop_while(&(&1 == ""))
      |> Enum.reverse()
      |> Enum.drop_while(&(&1 == ""))
      |> Enum.reverse()
      |> unwrap_lines()
      |> Enum.join("\n")

    if body == "", do: raise("CHANGELOG.md section for #{version} is empty")

    body = body <> "\n"

    if output do
      File.write!(output, body)
    else
      IO.write(body)
    end
  end

  defp unwrap_lines(lines) do
    {result, current} =
      Enum.reduce(lines, {[], nil}, fn line, {result, current} ->
        cond do
          String.trim(line) == "" ->
            {emit(result, current) ++ [""], nil}

          String.starts_with?(line, "#") or String.starts_with?(line, "- ") ->
            {emit(result, current), line}

          current == nil ->
            {result, String.trim(line)}

          true ->
            {result, current <> " " <> String.trim(line)}
        end
      end)

    emit(result, current)
  end

  defp emit(result, nil), do: result
  defp emit(result, line), do: result ++ [line]
end

NativeClipboard.ReleaseNotes.run(System.argv())
