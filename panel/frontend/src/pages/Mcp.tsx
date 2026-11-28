import { useState, useEffect } from "react";
import { Link, Navigate } from "react-router-dom";
import { useAuth } from "../context/AuthContext";
import { api } from "../api";

type ClientTab = "cursor" | "claude" | "generic";

function copyText(text: string) {
  return navigator.clipboard.writeText(text);
}

export default function Mcp() {
  const { user } = useAuth();
  const [enabled, setEnabled] = useState(false);
  const [running, setRunning] = useState(false);
  const [installed, setInstalled] = useState(false);
  const [bindMode, setBindMode] = useState("loopback");
  const [loaded, setLoaded] = useState(false);
  const [busy, setBusy] = useState(false);
  const [shownKey, setShownKey] = useState<string | null>(null);
  const [message, setMessage] = useState<{ text: string; type: "success" | "error" } | null>(null);
  const [clientTab, setClientTab] = useState<ClientTab>("cursor");
  const [copied, setCopied] = useState<string | null>(null);

  const origin = window.location.origin;
  const endpoint = bindMode === "direct"
    ? "Set LISTEN_ADDR in /etc/jazpanel/mcp.env (bypasses nginx / TLS)"
    : `${origin}/mcp`;

  const load = async () => {
    try {
      const [settings, status] = await Promise.all([
        api.get<Record<string, string>>("/settings"),
        api.get<{ mcp?: { installed?: boolean; running?: boolean } }>("/services/install-status").catch(() => ({})),
      ]);
      setEnabled(settings.mcp_server_enabled === "true");
      setBindMode(settings.mcp_bind_mode || "loopback");
      setInstalled(!!status.mcp?.installed);
      setRunning(!!status.mcp?.running);
    } catch {
      /* keep defaults */
    } finally {
      setLoaded(true);
    }
  };

  useEffect(() => { load(); }, []);

  const flashCopy = (id: string) => {
    setCopied(id);
    setTimeout(() => setCopied((c) => (c === id ? null : c)), 1500);
  };

  const clientConfig = (key: string) => JSON.stringify({
    mcpServers: {
      jazpanel: {
        url: `${origin}/mcp`,
        headers: { Authorization: `Bearer ${key}` },
      },
    },
  }, null, 2);

  const enableMcp = async (rotate: boolean) => {
    setBusy(true);
    setShownKey(null);
    setMessage(null);
    try {
      const created = await api.post<{ key: string }>("/api-keys", {
        name: rotate ? "MCP server (rotated)" : "MCP server",
      });
      if (!created.key) throw new Error("API key was not returned");
      await api.post("/services/install/mcp", { api_key: created.key });
      await api.put("/settings", {
        mcp_server_enabled: "true",
        mcp_bind_mode: bindMode,
      });
      setEnabled(true);
      setShownKey(created.key);
      setMessage({
        text: rotate
          ? "MCP key rotated — copy the new key now (shown once)."
          : "MCP server enabled — copy the key below into your AI client (shown once).",
        type: "success",
      });
      await load();
    } catch (e) {
      setMessage({ text: e instanceof Error ? e.message : "Failed to enable MCP server", type: "error" });
    } finally {
      setBusy(false);
    }
  };

  const disableMcp = async () => {
    setBusy(true);
    setMessage(null);
    try {
      await api.post("/services/uninstall/mcp", {});
      await api.put("/settings", {
        mcp_server_enabled: "false",
        mcp_bind_mode: bindMode,
      });
      setEnabled(false);
      setShownKey(null);
      setMessage({
        text: "MCP server disabled. Revoke the API key under My Account if you want to cut access.",
        type: "success",
      });
      await load();
    } catch (e) {
      setMessage({ text: e instanceof Error ? e.message : "Failed to disable MCP server", type: "error" });
    } finally {
      setBusy(false);
    }
  };

  const saveBindMode = async () => {
    setBusy(true);
    setMessage(null);
    try {
      await api.put("/settings", {
        mcp_server_enabled: enabled ? "true" : "false",
        mcp_bind_mode: bindMode,
      });
      setMessage({
        text: "Bind mode saved (display record). Loopback uses nginx; direct needs LISTEN_ADDR in /etc/jazpanel/mcp.env.",
        type: "success",
      });
    } catch (e) {
      setMessage({ text: e instanceof Error ? e.message : "Failed to save", type: "error" });
    } finally {
      setBusy(false);
    }
  };

  if (!user || user.role !== "admin") return <Navigate to="/" replace />;

  return (
    <div className="p-6 lg:p-8 max-w-4xl">
      <div className="flex flex-col sm:flex-row sm:items-center justify-between gap-3 mb-6 pb-4 border-b border-dark-600">
        <div>
          <h1 className="text-sm font-medium text-dark-300 uppercase font-mono tracking-widest">MCP</h1>
          <p className="text-sm text-dark-200 mt-1">
            Connect AI agents to JazPanel over the Model Context Protocol — same panel powers, Bearer API key auth.
          </p>
        </div>
      </div>

      {message && (
        <div
          className={`mb-4 px-4 py-3 rounded-lg text-sm border ${
            message.type === "success"
              ? "bg-rust-500/10 border-rust-500/30 text-rust-300"
              : "bg-danger-500/10 border-danger-500/30 text-danger-300"
          }`}
        >
          {message.text}
        </div>
      )}

      {/* Status */}
      <section className="bg-dark-800 rounded-lg border border-dark-500 overflow-hidden mb-6">
        <div className="px-5 py-3 border-b border-dark-600 flex flex-wrap items-center justify-between gap-2">
          <h2 className="text-xs font-medium text-dark-300 uppercase font-mono tracking-widest">Status</h2>
          <div className="flex flex-wrap gap-2 text-[10px] font-mono">
            <span className={`px-2 py-0.5 rounded ${enabled ? "bg-rust-500/20 text-rust-400" : "bg-dark-600 text-dark-300"}`}>
              {enabled ? "Enabled" : "Disabled"}
            </span>
            <span className={`px-2 py-0.5 rounded ${running ? "bg-rust-500/20 text-rust-400" : "bg-dark-600 text-dark-300"}`}>
              {running ? "Running" : "Not running"}
            </span>
            <span className={`px-2 py-0.5 rounded ${installed ? "bg-accent-500/20 text-accent-400" : "bg-dark-600 text-dark-300"}`}>
              {installed ? "Binary installed" : "Binary missing"}
            </span>
          </div>
        </div>
        <div className="p-5 space-y-4">
          <p className="text-sm text-dark-200">
            Endpoint: <code className="font-mono text-dark-50 text-xs break-all">{endpoint}</code>
          </p>
          <p className="text-xs text-dark-300">
            Enable mints a <code className="font-mono">jp_</code> key, writes <code className="font-mono">/etc/jazpanel/mcp.token</code>,
            and runs <code className="font-mono">systemctl enable --now jazpanel-mcp</code>.
          </p>
          <div className="flex flex-wrap gap-2">
            {!enabled ? (
              <button
                type="button"
                disabled={busy || !loaded}
                onClick={() => enableMcp(false)}
                className="px-4 py-2 text-sm font-medium rounded-md bg-rust-500 text-white hover:bg-rust-600 disabled:opacity-50"
              >
                {busy ? "Working…" : "Enable MCP"}
              </button>
            ) : (
              <>
                <button
                  type="button"
                  disabled={busy || !loaded}
                  onClick={disableMcp}
                  className="px-4 py-2 text-sm font-medium rounded-md bg-dark-600 text-dark-100 hover:bg-dark-500 disabled:opacity-50"
                >
                  {busy ? "Working…" : "Disable"}
                </button>
                <button
                  type="button"
                  disabled={busy || !loaded}
                  onClick={() => enableMcp(true)}
                  className="px-4 py-2 text-sm font-medium rounded-md border border-dark-500 text-dark-100 hover:bg-dark-700 disabled:opacity-50"
                >
                  Rotate key
                </button>
              </>
            )}
            <Link
              to="/account"
              className="px-4 py-2 text-sm font-medium rounded-md border border-dark-500 text-dark-200 hover:text-dark-50 hover:bg-dark-700"
            >
              Manage API keys
            </Link>
          </div>

          <div>
            <label htmlFor="mcp-bind-mode" className="block text-xs font-medium text-dark-100 mb-1">Bind mode</label>
            <select
              id="mcp-bind-mode"
              value={bindMode}
              onChange={(e) => setBindMode(e.target.value)}
              className="w-full max-w-md px-3 py-2 border border-dark-500 rounded-lg text-sm focus:ring-2 focus:ring-accent-500 outline-none bg-dark-900"
            >
              <option value="loopback">Loopback, proxied by nginx (recommended)</option>
              <option value="direct">Direct bind (advanced — bypasses nginx and TLS)</option>
            </select>
            <button
              type="button"
              onClick={saveBindMode}
              disabled={busy || !loaded}
              className="mt-2 px-3 py-1.5 text-xs font-medium rounded-md bg-dark-600 text-dark-100 hover:bg-dark-500 disabled:opacity-50"
            >
              Save bind mode
            </button>
          </div>
        </div>
      </section>

      {/* Connect */}
      <section className="bg-dark-800 rounded-lg border border-dark-500 overflow-hidden mb-6">
        <div className="px-5 py-3 border-b border-dark-600">
          <h2 className="text-xs font-medium text-dark-300 uppercase font-mono tracking-widest">Connect your AI</h2>
          <p className="text-xs text-dark-200 mt-0.5">
            Paste into Cursor or Claude Desktop. Auth is a Bearer <code className="font-mono">jp_</code> API key — not OAuth.
          </p>
        </div>
        <div className="p-5 space-y-4">
          {shownKey ? (
            <div className="border border-rust-500/40 bg-dark-900/50 rounded p-4 space-y-3">
              <div className="flex flex-wrap items-center justify-between gap-2">
                <p className="text-xs font-medium text-dark-50">API key (copy now — not shown again)</p>
                <button
                  type="button"
                  className="text-xs text-rust-400 hover:text-rust-300"
                  onClick={() => { copyText(shownKey); flashCopy("key"); }}
                >
                  {copied === "key" ? "Copied" : "Copy key"}
                </button>
              </div>
              <code className="block text-[11px] break-all text-rust-300 font-mono">{shownKey}</code>

              <div className="flex gap-4 text-sm font-mono border-b border-dark-600 pb-2 overflow-x-auto">
                {(["cursor", "claude", "generic"] as ClientTab[]).map((t) => (
                  <button
                    key={t}
                    type="button"
                    onClick={() => setClientTab(t)}
                    className={`whitespace-nowrap pb-1 ${
                      clientTab === t
                        ? "border-b-2 border-rust-500 text-dark-50"
                        : "text-dark-300 hover:text-dark-100"
                    }`}
                  >
                    {t === "cursor" ? "Cursor" : t === "claude" ? "Claude Desktop" : "Generic JSON"}
                  </button>
                ))}
              </div>

              <div className="space-y-2">
                {clientTab === "cursor" && (
                  <p className="text-[10px] text-dark-300">
                    Cursor → Settings → MCP → add server, or merge into your MCP config file:
                  </p>
                )}
                {clientTab === "claude" && (
                  <p className="text-[10px] text-dark-300">
                    Add under <code className="font-mono">mcpServers</code> in Claude Desktop&apos;s config JSON:
                  </p>
                )}
                {clientTab === "generic" && (
                  <p className="text-[10px] text-dark-300">
                    Any Streamable HTTP MCP client — URL <code className="font-mono">{origin}/mcp</code> with Bearer header:
                  </p>
                )}
                <div className="relative">
                  <pre className="text-[10px] overflow-x-auto text-dark-100 font-mono whitespace-pre-wrap bg-dark-900 border border-dark-600 rounded p-3">
                    {clientConfig(shownKey)}
                  </pre>
                  <button
                    type="button"
                    className="absolute top-2 right-2 text-[10px] px-2 py-1 rounded bg-dark-700 text-dark-100 hover:bg-dark-600"
                    onClick={() => { copyText(clientConfig(shownKey)); flashCopy("cfg"); }}
                  >
                    {copied === "cfg" ? "Copied" : "Copy config"}
                  </button>
                </div>
              </div>
            </div>
          ) : (
            <p className="text-sm text-dark-300">
              {enabled
                ? "The API key is only shown once at enable/rotate. Use Rotate key above, or mint a key under My Account and write it to /etc/jazpanel/mcp.token."
                : "Enable MCP above to mint a key and get client configs."}
            </p>
          )}
        </div>
      </section>

      {/* What you can ask */}
      <section className="bg-dark-800 rounded-lg border border-dark-500 overflow-hidden mb-6">
        <div className="px-5 py-3 border-b border-dark-600">
          <h2 className="text-xs font-medium text-dark-300 uppercase font-mono tracking-widest">What you can ask</h2>
        </div>
        <div className="p-5 space-y-3 text-sm text-dark-200">
          <p>
            Tools proxy the panel API (sites, apps, SSL, stacks, services, security, mail, DNS, backups, logs, …).
            Mutating tools require <code className="font-mono text-xs">confirm=true</code>.
          </p>
          <div className="border border-dark-600 bg-dark-900/50 rounded p-4 space-y-2">
            <p className="text-xs font-medium text-dark-50">Example: install Nod on a domain</p>
            <ol className="text-xs text-dark-300 list-decimal list-inside space-y-1">
              <li><code className="font-mono text-[10px]">install_service</code> with <code className="font-mono text-[10px]">service=nod</code>, <code className="font-mono text-[10px]">confirm=true</code></li>
              <li><code className="font-mono text-[10px]">create_site</code> with <code className="font-mono text-[10px]">runtime=proxy</code>, <code className="font-mono text-[10px]">proxy_port=4310</code>, your domain, <code className="font-mono text-[10px]">confirm=true</code></li>
              <li><code className="font-mono text-[10px]">issue_ssl</code> for that site, <code className="font-mono text-[10px]">confirm=true</code></li>
            </ol>
            <p className="text-[10px] text-dark-400">
              Do not use Nod&apos;s own HTTPS Compose profile — it fights the panel&apos;s nginx on ports 80/443.
            </p>
          </div>
          <p className="text-xs text-dark-300">
            MCP does <strong className="font-medium text-dark-100">not</strong> expose a raw terminal or arbitrary shell.
            It can only call panel tools. Use the in-panel Terminal for interactive shell access.
          </p>
        </div>
      </section>

      {/* How it works */}
      <section className="bg-dark-800 rounded-lg border border-dark-500 overflow-hidden mb-6">
        <div className="px-5 py-3 border-b border-dark-600">
          <h2 className="text-xs font-medium text-dark-300 uppercase font-mono tracking-widest">How it works</h2>
        </div>
        <div className="p-5 space-y-3 text-xs text-dark-300">
          <ol className="list-decimal list-inside space-y-1.5">
            <li>Nginx proxies <code className="font-mono">/mcp</code> to <code className="font-mono">jazpanel-mcp</code> on loopback.</li>
            <li>Clients send <code className="font-mono">Authorization: Bearer jp_…</code>; the token file must match.</li>
            <li>Tools call the panel API with the same key (audit-attributed).</li>
          </ol>
          <div className="border border-dark-600 bg-dark-900/50 rounded p-4 space-y-1.5">
            <p className="text-xs font-medium text-dark-100">Manual alternative</p>
            <ol className="list-decimal list-inside space-y-0.5">
              <li>Mint a key under <Link to="/account" className="text-rust-400 hover:text-rust-300 underline">My Account → API Keys</Link>.</li>
              <li>Save it to <code className="font-mono">/etc/jazpanel/mcp.token</code> (root:root, mode 600).</li>
              <li>Run <code className="font-mono">systemctl enable --now jazpanel-mcp</code>.</li>
            </ol>
          </div>
        </div>
      </section>

      {/* Security */}
      <section className="bg-dark-800 rounded-lg border border-dark-500 overflow-hidden">
        <div className="px-5 py-3 border-b border-dark-600">
          <h2 className="text-xs font-medium text-dark-300 uppercase font-mono tracking-widest">Security</h2>
        </div>
        <ul className="p-5 text-xs text-dark-300 list-disc list-inside space-y-1.5">
          <li>The MCP key has the same powers as that panel account over the API — treat it like a root credential for the panel.</li>
          <li>Disable stops the unit but does <strong className="text-dark-100">not</strong> revoke the key — revoke under My Account.</li>
          <li>Destructive tools refuse unless the AI passes <code className="font-mono">confirm=true</code>.</li>
        </ul>
      </section>
    </div>
  );
}
