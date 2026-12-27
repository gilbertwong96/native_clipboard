defmodule NativeClipboard.Backend.Native do
  @moduledoc false

  @behaviour NativeClipboard.Backend

  @platform_capabilities %{
    darwin: %{get_text: true, set_text: true, get_image: true, get_file_paths: true},
    win32: %{get_text: true, set_text: true, get_image: true, get_file_paths: true},
    linux_x11: %{get_text: true, set_text: false, get_image: true, get_file_paths: false}
  }

  @impl true
  def capabilities do
    platform = platform_for(:os.type(), system_env())

    with {:ok, operations} <- Map.fetch(@platform_capabilities, platform),
         true <- nif_loaded?(nif_module()) do
      Map.merge(%{backend: :native, platform: platform}, operations)
    else
      _unavailable -> unavailable_capabilities(platform)
    end
  end

  @impl true
  def get_text, do: run(:get_text, [display()])

  @impl true
  def set_text(text), do: run(:set_text, [text, display()])

  @impl true
  def get_image do
    case run(:get_image, [display()]) do
      {:ok, {data, mime_type}} -> {:ok, %{data: data, mime_type: mime_type}}
      other -> other
    end
  end

  @impl true
  def get_file_paths, do: run(:get_file_paths, [display()])

  @doc false
  @spec platform_for({:unix | :win32, atom()}, map()) :: NativeClipboard.platform()
  def platform_for({:unix, :darwin}, _env), do: :darwin
  def platform_for({:win32, _release}, _env), do: :win32

  def platform_for({:unix, :linux}, env) do
    cond do
      env["WAYLAND_DISPLAY"] not in [nil, ""] -> :unsupported
      wayland_session?(env["XDG_SESSION_TYPE"]) -> :unsupported
      env["DISPLAY"] not in [nil, ""] -> :linux_x11
      true -> :unsupported
    end
  end

  def platform_for(_os_type, _env), do: :unsupported

  @doc false
  @spec nif_loaded?(module()) :: boolean()
  def nif_loaded?(module \\ NativeClipboard.NIF) do
    Code.ensure_loaded?(module) and function_exported?(module, :get_text, 1)
  end

  defp unavailable_capabilities(platform) do
    %{
      backend: :unavailable,
      platform: platform,
      get_text: false,
      set_text: false,
      get_image: false,
      get_file_paths: false
    }
  end

  defp run(operation, args) do
    caps = capabilities()
    nif = nif_module()

    cond do
      caps.backend != :native ->
        {:error, :unavailable}

      not Map.fetch!(caps, operation) ->
        {:error, :unsupported}

      function_exported?(nif, operation, length(args)) ->
        call_nif(nif, operation, args)

      true ->
        {:error, :unavailable}
    end
  end

  defp call_nif(nif, operation, args) do
    apply(nif, operation, args)
  rescue
    error in ErlangError ->
      if error.original == :nif_not_loaded do
        {:error, :unavailable}
      else
        reraise error, __STACKTRACE__
      end
  end

  defp wayland_session?(value) when is_binary(value),
    do: String.downcase(value) == "wayland"

  defp wayland_session?(_value), do: false

  defp system_env do
    for key <- ["WAYLAND_DISPLAY", "XDG_SESSION_TYPE", "DISPLAY"],
        value = System.get_env(key),
        into: %{},
        do: {key, value}
  end

  defp display, do: System.get_env("DISPLAY")

  defp nif_module, do: Application.get_env(:native_clipboard, :nif, NativeClipboard.NIF)
end
