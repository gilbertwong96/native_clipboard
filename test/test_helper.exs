Code.require_file("support/fake_backend.exs", __DIR__)
Code.require_file("support/fake_nif.exs", __DIR__)

exclude =
  if System.get_env("NATIVE_CLIPBOARD_INTEGRATION") == "1",
    do: [],
    else: [:integration]

ExUnit.start(exclude: exclude)
