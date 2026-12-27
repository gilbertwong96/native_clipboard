# Extracts a CHANGELOG.md version section body for a GitHub Release.
#
# Usage: elixir scripts/release_notes.exs <tag> [output_path]
#
# Example: elixir scripts/release_notes.exs v0.1.0 /tmp/native_clipboard-0.1.0-release-notes.md

[tag | rest] = System.argv()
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
  |> Enum.join("\n")

if body == "", do: raise("CHANGELOG.md section for #{version} is empty")

body = body <> "\n"

if output do
  File.write!(output, body)
else
  IO.write(body)
end
