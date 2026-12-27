defmodule NativeClipboard.MixProject do
  use Mix.Project

  @version "0.1.0"
  @source_url "https://github.com/gilbertwong96/native_clipboard"

  def project do
    [
      app: :native_clipboard,
      version: @version,
      elixir: "~> 1.20",
      start_permanent: Mix.env() == :prod,
      test_ignore_filters: [~r"test/support/"],
      description: "Native OS clipboard access for Elixir via precompiled Rustler NIFs",
      source_url: @source_url,
      package: package(),
      docs: docs(),
      deps: deps(),
      dialyzer: [
        plt_add_apps: [:ex_unit],
        plt_local_path: "priv/plts",
        plt_core_path: "priv/plts/core"
      ],
      test_coverage: [
        summary: [threshold: 90],
        ignore_modules: [~r/^NativeClipboard\.NIF$/]
      ],
      aliases: aliases()
    ]
  end

  # Run "mix help compile.app" to learn about applications.
  def application do
    [
      extra_applications: [:logger]
    ]
  end

  def cli do
    [
      preferred_envs: [ci: :test]
    ]
  end

  # Run "mix help deps" to learn about dependencies.
  defp deps do
    [
      {:ex_slop, "~> 0.4", only: [:dev, :test], runtime: false},
      {:reach, "~> 2.0", only: [:dev, :test], runtime: false},
      {:ex_dna, "~> 1.0", only: [:dev, :test], runtime: false},
      {:dialyxir, "~> 1.0", only: [:dev, :test], runtime: false},
      {:credo, "~> 1.0", only: [:dev, :test], runtime: false},
      {:spec_lint, "~> 0.1", only: [:dev, :test], runtime: false},
      {:vibe_kit, "~> 0.1", only: [:dev, :test], runtime: false},
      {:ex_doc, "~> 0.38", only: :dev, runtime: false},
      {:rustler_precompiled, "~> 0.10"},
      {:rustler, ">= 0.0.0", optional: true}
    ]
  end

  defp package do
    [
      licenses: ["MIT"],
      links: %{"GitHub" => @source_url},
      files: [
        "lib",
        "native/native_clipboard_nif/src",
        "native/native_clipboard_nif/.cargo",
        "native/native_clipboard_nif/Cargo.toml",
        "native/native_clipboard_nif/Cargo.lock",
        "checksum-*.exs",
        ".formatter.exs",
        "CHANGELOG.md",
        "LICENSE",
        "README.md",
        "mix.exs"
      ]
    ]
  end

  defp docs do
    [
      main: "readme",
      extras: ["README.md", "CHANGELOG.md"],
      source_url: @source_url,
      source_ref: "v#{@version}"
    ]
  end

  defp aliases() do
    [
      ci: [
        "compile --warnings-as-errors",
        "format --check-formatted",
        "cmd cargo fmt --manifest-path native/native_clipboard_nif/Cargo.toml --check",
        "test --cover",
        "cmd cargo test --manifest-path native/native_clipboard_nif/Cargo.toml",
        "cmd cargo clippy --manifest-path native/native_clipboard_nif/Cargo.toml --all-targets -- -D warnings",
        "cmd cargo clippy --manifest-path native/native_clipboard_nif/Cargo.toml --target x86_64-unknown-linux-gnu --all-targets -- -D warnings",
        "cmd cargo clippy --manifest-path native/native_clipboard_nif/Cargo.toml --target x86_64-pc-windows-msvc --all-targets -- -D warnings",
        "credo --strict",
        "dialyzer",
        "ex_dna --max-clones 0",
        "reach.check --arch --smells",
        # reach.check purges modules in this VM, so spec_lint runs in its own process.
        fn _ ->
          case Mix.shell().cmd("mix spec_lint", env: [{"MIX_ENV", "test"}]) do
            0 -> :ok
            status -> Mix.raise("spec_lint failed with exit status #{status}")
          end
        end
      ]
    ]
  end
end
