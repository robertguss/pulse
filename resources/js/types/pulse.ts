export type ProviderKind = 'openrouter' | 'anthropic' | 'openai' | 'google' | 'custom';

export interface Bot {
    id: number;
    slug: string;
    name: string;
    description: string | null;
    avatar_emoji: string;
    default_provider: string;
    default_model: string;
}

export interface Thread {
    id: number;
    bot_id: number;
    title: string;
    source: 'chat' | 'routine';
    provider_override: string | null;
    model_override: string | null;
    status: 'idle' | 'running' | 'awaiting_approval' | 'failed';
    last_message_at: string | null;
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

export type WorkspaceTab = 'chat' | 'memory' | 'approvals' | 'settings';

export function formatUsdMicros(micros: number): string {
    const dollars = micros / 1_000_000;
    if (dollars === 0) return '$0.00';
    if (dollars < 0.01) return `$${dollars.toFixed(4)}`;
    return `$${dollars.toFixed(2)}`;
}
