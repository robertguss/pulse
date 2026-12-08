import { Form, router } from '@inertiajs/react';
import { useState } from 'react';
import type {
    Bot,
    BotMcpGrant,
    DiscoveredTool,
    McpInstanceSummary,
    McpOAuthStatus,
    McpTransport,
    ToolPolicy,
    ToolPolicyLevel,
} from '@/types/pulse';

interface IntegrationsPanelProps {
    bot: Bot | null;
    mcpInstances: McpInstanceSummary[];
    mcpSecretKeys: Record<number, string[]>;
    mcpOAuthStatus: Record<number, McpOAuthStatus>;
    botGrants: BotMcpGrant[];
    toolPolicies: ToolPolicy[];
    allBuiltins: string[];
}

export function IntegrationsPanel({
    bot,
    mcpInstances,
    mcpSecretKeys,
    mcpOAuthStatus,
    botGrants,
    toolPolicies,
    allBuiltins,
}: IntegrationsPanelProps) {
    const [discoveries, setDiscoveries] = useState<
        Record<number, { loading: boolean; tools: DiscoveredTool[]; error?: string }>
    >({});
    const [editingInstanceId, setEditingInstanceId] = useState<number | null>(null);
    const [newTransport, setNewTransport] = useState<McpTransport>('streamable_http');

    const enabledBuiltins: string[] = (() => {
        if (!bot) return [];
        try {
            const parsed: unknown = JSON.parse(bot.enabled_builtins_json);
            return Array.isArray(parsed) ? parsed.filter((v): v is string => typeof v === 'string') : [];
        } catch {
            return [];
        }
    })();

    const toggleBuiltin = (name: string) => {
        if (!bot) return;
        const next = enabledBuiltins.includes(name)
            ? enabledBuiltins.filter((item) => item !== name)
            : [...enabledBuiltins, name];
        router.put(`/bots/${bot.id}/builtins`, { builtins_csv: next.join(',') }, { preserveScroll: true });
    };

    const discoverTools = (instanceId: number) => {
        setDiscoveries((prev) => ({ ...prev, [instanceId]: { loading: true, tools: [] } }));
        void fetch(`/api/v1/mcp-instances/${instanceId}/discover`, { method: 'POST' })
            .then((res) => res.json())
            .then((data: { tools?: DiscoveredTool[]; error?: string }) => {
                setDiscoveries((prev) => ({
                    ...prev,
                    [instanceId]: {
                        loading: false,
                        tools: data.tools ?? [],
                        error: data.error,
                    },
                }));
            })
            .catch(() => {
                setDiscoveries((prev) => ({
                    ...prev,
                    [instanceId]: { loading: false, tools: [], error: 'Discovery request failed.' },
                }));
            });
    };

    const setToolPolicy = (toolName: string, policy: ToolPolicyLevel) => {
        if (!bot) return;
        router.post(`/bots/${bot.id}/tool-policies`, { tool_name: toolName, policy }, { preserveScroll: true });
    };

    return (
        <div className="grid gap-5 lg:grid-cols-2">
            <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                <div>
                    <h2 className="text-sm font-semibold text-white">Named MCP Instances</h2>
                    <p className="mt-1 text-xs text-zinc-400">
                        Separate instances keep Work vs. Personal accounts isolated. Secrets are encrypted at rest and
                        injected blindly at spawn/request time.
                    </p>
                </div>

                <Form
                    action="/mcp-instances"
                    method="post"
                    resetOnSuccess
                    className="flex flex-col gap-2.5 rounded-xl border border-zinc-800 bg-zinc-950 p-3.5"
                >
                    {({ errors, processing }) => (
                        <>
                            <div className="grid gap-2 sm:grid-cols-2">
                                <input
                                    name="name"
                                    placeholder="slug (e.g. slack-work, mercury-ro)"
                                    required
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                />
                                <input
                                    name="label"
                                    placeholder="Label (e.g. Work Slack)"
                                    required
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                />
                            </div>
                            {errors.name && <p className="text-xs text-rose-400">{errors.name}</p>}

                            <div className="grid gap-2 sm:grid-cols-3">
                                <select
                                    name="transport"
                                    value={newTransport}
                                    onChange={(event) => setNewTransport(event.target.value as McpTransport)}
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                >
                                    <option value="streamable_http">Streamable HTTP</option>
                                    <option value="stdio">Stdio Process</option>
                                </select>
                                <input
                                    name="command_or_url"
                                    placeholder={
                                        newTransport === 'streamable_http'
                                            ? 'MCP URL (e.g. https://mcp.notion.com/mcp)'
                                            : 'Command (e.g. npx or /usr/local/bin/...)'
                                    }
                                    required
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none sm:col-span-2"
                                />
                            </div>

                            {newTransport === 'stdio' && (
                                <textarea
                                    name="args_text"
                                    rows={2}
                                    placeholder="Stdio arguments (one per line, optional)"
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                />
                            )}

                            <textarea
                                name="secrets_text"
                                rows={2}
                                placeholder={
                                    newTransport === 'streamable_http'
                                        ? 'Optional HTTP headers (KEY=VALUE, e.g. x-api-key=YOUR_KEY). Leave blank for OAuth servers.'
                                        : 'Encrypted environment variables (KEY=VALUE, one per line)'
                                }
                                className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                            />
                            {errors.secrets_text && <p className="text-xs text-rose-400">{errors.secrets_text}</p>}

                            <button
                                type="submit"
                                disabled={processing}
                                className="rounded-lg bg-white px-3.5 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                            >
                                {processing ? 'Saving...' : 'Add MCP Instance'}
                            </button>
                        </>
                    )}
                </Form>

                <div className="flex flex-col gap-2">
                    {mcpInstances.length === 0 ? (
                        <p className="rounded-xl border border-dashed border-zinc-800 p-4 text-center text-xs text-zinc-500">
                            No MCP instances registered yet.
                        </p>
                    ) : (
                        mcpInstances.map((instance) => {
                            const disc = discoveries[instance.id];
                            const storedKeys = mcpSecretKeys[instance.id] ?? [];
                            const oauth = mcpOAuthStatus[instance.id];
                            const isEditing = editingInstanceId === instance.id;

                            return (
                                <div
                                    key={instance.id}
                                    className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5"
                                >
                                    <div className="flex flex-wrap items-center justify-between gap-2">
                                        <div className="min-w-0">
                                            <div className="flex flex-wrap items-center gap-2">
                                                <span className="truncate text-sm font-medium text-white">
                                                    {instance.label}
                                                </span>
                                                <code className="rounded bg-zinc-800 px-1.5 py-0.5 text-[11px] text-sky-300">
                                                    {instance.name}
                                                </code>
                                                <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-400 uppercase">
                                                    {instance.transport}
                                                </span>
                                                {oauth?.connected ? (
                                                    <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 text-[10px] font-medium text-emerald-300">
                                                        OAuth
                                                        {oauth.workspace_name
                                                            ? `: ${oauth.workspace_name}`
                                                            : ' connected'}
                                                    </span>
                                                ) : storedKeys.length > 0 ? (
                                                    <span className="rounded bg-emerald-500/15 px-1.5 py-0.5 font-mono text-[10px] text-emerald-300">
                                                        keys: {storedKeys.join(', ')}
                                                    </span>
                                                ) : (
                                                    <span className="rounded bg-zinc-900 px-1.5 py-0.5 text-[10px] text-zinc-500">
                                                        no auth yet
                                                    </span>
                                                )}
                                            </div>
                                            <p className="mt-0.5 truncate text-xs text-zinc-500">
                                                {instance.command_or_url}
                                            </p>
                                        </div>
                                        <div className="flex shrink-0 flex-wrap items-center gap-1.5">
                                            {instance.transport === 'streamable_http' && (
                                                <a
                                                    href={`/mcp-instances/${instance.id}/oauth/start`}
                                                    className="rounded-lg bg-emerald-500/15 px-2.5 py-1 text-xs font-medium text-emerald-300 ring-1 ring-emerald-500/30 transition hover:bg-emerald-500/25"
                                                >
                                                    {oauth?.connected ? 'Reconnect OAuth' : 'Connect OAuth'}
                                                </a>
                                            )}
                                            <button
                                                type="button"
                                                onClick={() => setEditingInstanceId(isEditing ? null : instance.id)}
                                                className="rounded-lg bg-zinc-800 px-2.5 py-1 text-xs text-zinc-200 transition hover:bg-zinc-700"
                                            >
                                                {isEditing ? 'Close' : 'Edit / Keys'}
                                            </button>
                                            <button
                                                type="button"
                                                onClick={() => discoverTools(instance.id)}
                                                disabled={disc?.loading}
                                                className="rounded-lg bg-zinc-800 px-2.5 py-1 text-xs text-zinc-200 transition hover:bg-zinc-700 disabled:opacity-50"
                                            >
                                                {disc?.loading ? 'Probing...' : 'Discover'}
                                            </button>
                                            <button
                                                type="button"
                                                onClick={() => router.delete(`/mcp-instances/${instance.id}`)}
                                                className="rounded-lg bg-zinc-800 px-2.5 py-1 text-xs text-rose-300 transition hover:bg-zinc-700"
                                            >
                                                Remove
                                            </button>
                                        </div>
                                    </div>

                                    {isEditing && (
                                        <Form
                                            action={`/mcp-instances/${instance.id}`}
                                            method="patch"
                                            onSuccess={() => setEditingInstanceId(null)}
                                            className="mt-3 flex flex-col gap-2 rounded-xl border border-zinc-800 bg-zinc-900/70 p-3"
                                        >
                                            {({ errors, processing }) => (
                                                <>
                                                    <div className="grid gap-2 sm:grid-cols-2">
                                                        <input
                                                            name="label"
                                                            defaultValue={instance.label}
                                                            required
                                                            className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                                        />
                                                        <input
                                                            name="command_or_url"
                                                            defaultValue={instance.command_or_url}
                                                            required
                                                            className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                                        />
                                                    </div>
                                                    <textarea
                                                        name="secrets_text"
                                                        rows={2}
                                                        placeholder={
                                                            instance.transport === 'streamable_http'
                                                                ? 'Add/rotate encrypted HTTP headers (KEY=VALUE, e.g. x-api-key=YOUR_KEY). Leave blank to keep existing secrets.'
                                                                : 'Add/rotate encrypted environment variables (KEY=VALUE). Leave blank to keep existing secrets.'
                                                        }
                                                        className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                                    />
                                                    {errors.secrets_text && (
                                                        <p className="text-xs text-rose-400">{errors.secrets_text}</p>
                                                    )}
                                                    <div className="flex justify-end">
                                                        <button
                                                            type="submit"
                                                            disabled={processing}
                                                            className="rounded-lg bg-white px-3 py-1.5 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                                                        >
                                                            {processing ? 'Saving...' : 'Save Changes'}
                                                        </button>
                                                    </div>
                                                </>
                                            )}
                                        </Form>
                                    )}

                                    {disc?.error && <p className="mt-2 text-xs text-rose-400">{disc.error}</p>}

                                    {disc && disc.tools.length > 0 && (
                                        <div className="mt-2.5 flex flex-col gap-1.5 border-t border-zinc-800 pt-2.5">
                                            {disc.tools.map((tool) => (
                                                <div
                                                    key={tool.name}
                                                    className="flex items-center justify-between gap-2 text-xs"
                                                >
                                                    <div className="min-w-0">
                                                        <code className="text-sky-300">{tool.name}</code>
                                                        <p className="truncate text-[11px] text-zinc-500">
                                                            {tool.description}
                                                        </p>
                                                    </div>
                                                    {bot && (
                                                        <div className="flex shrink-0 gap-1">
                                                            {(['allow', 'ask', 'block'] as ToolPolicyLevel[]).map(
                                                                (level) => (
                                                                    <button
                                                                        key={level}
                                                                        type="button"
                                                                        onClick={() => setToolPolicy(tool.name, level)}
                                                                        className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-zinc-300 capitalize hover:bg-zinc-700"
                                                                    >
                                                                        {level}
                                                                    </button>
                                                                ),
                                                            )}
                                                        </div>
                                                    )}
                                                </div>
                                            ))}
                                        </div>
                                    )}
                                </div>
                            );
                        })
                    )}
                </div>
            </section>

            {bot && (
                <section className="flex flex-col gap-5 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                    <div>
                        <h2 className="text-sm font-semibold text-white">
                            {bot.avatar_emoji} {bot.name} Capability & Policy Matrix
                        </h2>
                        <p className="mt-1 text-xs text-zinc-400">
                            Enforced deterministically in Rust before any tool runs. Unlisted MCP instances are blocked.
                        </p>
                    </div>

                    <div className="flex flex-col gap-2">
                        <h3 className="text-xs font-semibold tracking-wider text-zinc-400 uppercase">Built-in Tools</h3>
                        <div className="flex flex-wrap gap-2">
                            {allBuiltins.map((toolName) => {
                                const enabled = enabledBuiltins.includes(toolName);
                                return (
                                    <button
                                        key={toolName}
                                        type="button"
                                        onClick={() => toggleBuiltin(toolName)}
                                        className={`rounded-lg px-2.5 py-1.5 font-mono text-xs transition ${
                                            enabled
                                                ? 'bg-emerald-500/15 text-emerald-300 ring-1 ring-emerald-500/30'
                                                : 'bg-zinc-950 text-zinc-500 ring-1 ring-zinc-800'
                                        }`}
                                    >
                                        {enabled ? '✓ ' : ''}
                                        {toolName}
                                    </button>
                                );
                            })}
                        </div>
                    </div>

                    <div className="flex flex-col gap-2.5 border-t border-zinc-800 pt-4">
                        <h3 className="text-xs font-semibold tracking-wider text-zinc-400 uppercase">
                            Granted MCP Instances
                        </h3>

                        {mcpInstances.length > 0 && (
                            <Form
                                action={`/bots/${bot.id}/mcp-grants`}
                                method="post"
                                className="flex flex-wrap items-center gap-2"
                            >
                                {({ processing }) => (
                                    <>
                                        <select
                                            name="mcp_instance_id"
                                            className="flex-1 rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                        >
                                            {mcpInstances.map((instance) => (
                                                <option key={instance.id} value={instance.id}>
                                                    {instance.label} ({instance.name})
                                                </option>
                                            ))}
                                        </select>
                                        <select
                                            name="default_policy"
                                            defaultValue="ask"
                                            className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                        >
                                            <option value="ask">Default: Ask</option>
                                            <option value="allow">Default: Allow</option>
                                            <option value="block">Default: Block</option>
                                        </select>
                                        <button
                                            type="submit"
                                            disabled={processing}
                                            className="rounded-lg bg-white px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-zinc-200 disabled:opacity-50"
                                        >
                                            Grant
                                        </button>
                                    </>
                                )}
                            </Form>
                        )}

                        {botGrants.length === 0 ? (
                            <p className="text-xs text-zinc-500">
                                No MCP instances granted to {bot.name}. All external MCP tools are blocked.
                            </p>
                        ) : (
                            <div className="flex flex-col gap-1.5">
                                {botGrants.map((grant) => (
                                    <div
                                        key={grant.id}
                                        className="flex items-center justify-between rounded-xl border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs"
                                    >
                                        <div className="flex items-center gap-2">
                                            <span className="font-medium text-white">
                                                {grant.mcp_instance?.label ?? `MCP #${grant.mcp_instance_id}`}
                                            </span>
                                            <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[10px] text-amber-300 uppercase">
                                                default: {grant.default_policy}
                                            </span>
                                        </div>
                                        <button
                                            type="button"
                                            onClick={() => router.delete(`/mcp-grants/${grant.id}`)}
                                            className="text-rose-300 hover:underline"
                                        >
                                            Revoke
                                        </button>
                                    </div>
                                ))}
                            </div>
                        )}
                    </div>

                    <div className="flex flex-col gap-2.5 border-t border-zinc-800 pt-4">
                        <h3 className="text-xs font-semibold tracking-wider text-zinc-400 uppercase">
                            Per-Tool Policy Overrides
                        </h3>

                        <Form
                            action={`/bots/${bot.id}/tool-policies`}
                            method="post"
                            resetOnSuccess
                            className="flex flex-wrap items-center gap-2"
                        >
                            {({ processing }) => (
                                <>
                                    <input
                                        name="tool_name"
                                        placeholder="Tool name (e.g. memory_write or slack-work__post_message)"
                                        required
                                        className="min-w-0 flex-1 rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 font-mono text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                    />
                                    <select
                                        name="policy"
                                        defaultValue="ask"
                                        className="rounded-lg border border-zinc-800 bg-zinc-950 px-2.5 py-1.5 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                    >
                                        <option value="allow">Allow</option>
                                        <option value="ask">Ask</option>
                                        <option value="block">Block</option>
                                    </select>
                                    <button
                                        type="submit"
                                        disabled={processing}
                                        className="rounded-lg bg-white px-3 py-1.5 text-xs font-semibold text-zinc-950 hover:bg-zinc-200 disabled:opacity-50"
                                    >
                                        Save
                                    </button>
                                </>
                            )}
                        </Form>

                        {toolPolicies.length === 0 ? (
                            <p className="text-xs text-zinc-500">No per-tool overrides configured yet.</p>
                        ) : (
                            <div className="flex flex-col gap-1.5">
                                {toolPolicies.map((rule) => (
                                    <div
                                        key={rule.id}
                                        className="flex items-center justify-between rounded-xl border border-zinc-800 bg-zinc-950/70 px-3 py-2 text-xs"
                                    >
                                        <div className="flex items-center gap-2">
                                            <code className="text-sky-300">{rule.tool_name}</code>
                                            <span
                                                className={`rounded px-1.5 py-0.5 text-[10px] uppercase ${
                                                    rule.policy === 'allow'
                                                        ? 'bg-emerald-500/15 text-emerald-300'
                                                        : rule.policy === 'ask'
                                                          ? 'bg-amber-500/15 text-amber-300'
                                                          : 'bg-rose-500/15 text-rose-300'
                                                }`}
                                            >
                                                {rule.policy}
                                            </span>
                                        </div>
                                        <button
                                            type="button"
                                            onClick={() => router.delete(`/tool-policies/${rule.id}`)}
                                            className="text-rose-300 hover:underline"
                                        >
                                            Remove
                                        </button>
                                    </div>
                                ))}
                            </div>
                        )}
                    </div>
                </section>
            )}
        </div>
    );
}
