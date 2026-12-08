export type ProviderKind = 'openrouter' | 'anthropic' | 'openai' | 'google' | 'custom';
export type McpTransport = 'stdio' | 'streamable_http';
export type ToolPolicyLevel = 'allow' | 'ask' | 'block';

export interface Bot {
    id: number;
    slug: string;
    name: string;
    description: string | null;
    avatar_emoji: string;
    default_provider: string;
    default_model: string;
    enabled_builtins_json: string;
}

export interface Thread {
    id: number;
    bot_id: number;
    routine_id: number | null;
    title: string;
    source: 'chat' | 'routine';
    provider_override: string | null;
    model_override: string | null;
    status: 'idle' | 'running' | 'awaiting_approval' | 'failed';
    last_message_at: string | null;
    compacted_through_message_id: number | null;
    created_at: string;
}

export interface Message {
    id: number;
    thread_id: number;
    role: 'user' | 'assistant' | 'tool';
    content_md: string;
    provider: string | null;
    model: string | null;
    input_tokens: number;
    cached_tokens: number;
    output_tokens: number;
    cost_usd_micros: number;
    error_text: string | null;
    tool_calls_json: string | null;
    tool_call_id: string | null;
    created_at: string;
}

export interface BotMemory {
    slug: string;
    soul_md: string;
    memory_md: string;
}

export interface Approval {
    id: number;
    bot_id: number;
    thread_id: number | null;
    workflow_run_id: string;
    tool_name: string;
    tool_args_json: string;
    status: 'pending' | 'approved' | 'denied';
    decided_at: string | null;
    created_at: string;
    bot?: Bot;
}

export interface ProviderKeySummary {
    id: number;
    provider: ProviderKind;
    label: string;
    base_url: string | null;
    enabled: boolean;
    created_at: string;
}

export interface McpInstanceSummary {
    id: number;
    name: string;
    label: string;
    transport: McpTransport;
    command_or_url: string;
    args_json: string;
    enabled: boolean;
    created_at: string;
}

export interface McpOAuthStatus {
    connected: boolean;
    workspace_name: string | null;
    expires_at: number | null;
}

export interface BotMcpGrant {
    id: number;
    bot_id: number;
    mcp_instance_id: number;
    default_policy: ToolPolicyLevel;
    mcp_instance?: McpInstanceSummary;
}

export interface ToolPolicy {
    id: number;
    bot_id: number;
    tool_name: string;
    policy: ToolPolicyLevel;
}

export interface DiscoveredTool {
    name: string;
    description: string;
}

export interface BotSpend {
    bot_id: number;
    bot_slug: string;
    bot_name: string;
    message_count: number;
    input_tokens: number;
    cached_tokens: number;
    output_tokens: number;
    cost_usd_micros: number;
}

export interface SpendSummary {
    total_input_tokens: number;
    total_cached_tokens: number;
    total_output_tokens: number;
    total_cost_usd_micros: number;
    per_bot: BotSpend[];
}

export interface GuardrailStatus {
    hourly_spend_cap_micros: number | null;
    daily_spend_cap_micros: number | null;
    hourly_spent_micros: number;
    daily_spent_micros: number;
    routines_paused: boolean;
}

export interface SearchHit {
    message_id: number;
    thread_id: number;
    thread_title: string;
    bot_id: number;
    bot_slug: string;
    bot_name: string;
    role: string;
    snippet: string;
}

export interface Routine {
    id: number;
    bot_id: number;
    name: string;
    schedule_text: string;
    schedule_cron: string;
    timezone: string;
    prompt: string;
    provider_override: string | null;
    model_override: string | null;
    enabled: boolean;
    last_run_at: string | null;
    next_run_at: string | null;
    created_at: string;
    updated_at: string;
}

export interface PushSubscriptionSummary {
    id: number;
    device_label: string;
    endpoint: string;
    created_at: string;
}

export type WorkspaceTab = 'chat' | 'routines' | 'memory' | 'tools' | 'approvals' | 'settings';

export function formatUsdMicros(micros: number): string {
    const dollars = micros / 1_000_000;
    if (dollars === 0) return '$0.00';
    if (dollars < 0.01) return `$${dollars.toFixed(4)}`;
    return `$${dollars.toFixed(2)}`;
}
