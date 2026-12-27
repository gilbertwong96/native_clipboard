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
    platform = platform_for(:os.type(), System.get_env())

    with {:ok, operations} <- Map.fetch(@platform_capabilities, platform),
         true <- nif_loaded?(nif_module()) do
      Map.merge(%{backend: :native, platform: platform}, operations)
    else
      _unavailable -> unavailable_capabilities(platform)
    end
  end

  @impl true
  def get_text, do: run(:get_text)

  @impl true
  def set_text(text), do: run(:set_text, [text])

  @impl true
  def get_image do
    case run(:get_image) do
      {:ok, {data, mime_type}} -> {:ok, %{data: data, mime_type: mime_type}}
      other -> other
    end
  end

  @impl true
  def get_file_paths, do: run(:get_file_paths)

  @doc false
  @spec platform_for({:unix | :win32, atom()}, map()) :: NativeClipboard.platform()
  def platform_for({:unix, :darwin}, _env), do: :darwin
  def platform_for({:win32, _release}, _env), do: :win32

  def platform_for({:unix, :linux}, env) do
    cond do
      Map.has_key?(env, "WAYLAND_DISPLAY") -> :unsupported
      env["XDG_SESSION_TYPE"] == "wayland" -> :unsupported
      env["DISPLAY"] not in [nil, ""] -> :linux_x11
      true -> :unsupported
    end
  end

  def platform_for(_os_type, _env), do: :unsupported

  @doc false
  @spec nif_loaded?(module()) :: boolean()
  def nif_loaded?(module \\ NativeClipboard.NIF) do
    Code.ensure_loaded?(module) and function_exported?(module, :get_text, 0)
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

  defp run(operation, args \\ []) do
    caps = capabilities()
    nif = nif_module()

    cond do
      caps.backend != :native ->
        {:error, :unavailable}

      not Map.fetch!(caps, operation) ->
        {:error, :unsupported}

      function_exported?(nif, operation, length(args)) ->
        apply(nif, operation, args)

      true ->
        {:error, :unavailable}
    end
  end

  defp nif_module, do: Application.get_env(:native_clipboard, :nif, NativeClipboard.NIF)
end
