import Config

if config_env() in [:dev, :test] do
  config :native_clipboard, build_from_source: true
end
