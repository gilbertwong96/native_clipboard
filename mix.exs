defmodule NativeClipboard.MixProject do
  use Mix.Project

  def project do
    [
      app: :native_clipboard,
      version: "0.1.0",
      elixir: "~> 1.20",
      start_permanent: Mix.env() == :prod,
      test_ignore_filters: [~r"test/support/"],
      description: "Native OS clipboard access for Elixir via precompiled Rustler NIFs",
      source_url: "https://github.com/gilbertwong96/native_clipboard",
      package: package(),
      deps: deps()
    ]
  end

  # Run "mix help compile.app" to learn about applications.
  def application do
    [
      extra_applications: [:logger]
    ]
  end

  # Run "mix help deps" to learn about dependencies.
  defp deps do
    [
      {:rustler_precompiled, "~> 0.10"},
      {:rustler, ">= 0.0.0", optional: true}
    ]
  end

  defp package do
    [
      licenses: ["MIT"],
      links: %{"GitHub" => "https://github.com/gilbertwong96/native_clipboard"},
      files: [
        "lib",
        "native/native_clipboard_nif/src",
        "native/native_clipboard_nif/.cargo",
        "native/native_clipboard_nif/Cargo.toml",
        "native/native_clipboard_nif/Cargo.lock",
        "checksum-*.exs",
        "LICENSE",
        "README.md",
        "mix.exs"
      ]
    ]
  end
end
