import { Form, router } from '@inertiajs/react';
import { GuardrailsCard } from '@/components/GuardrailsCard';
import { PushNotificationsCard } from '@/components/PushNotificationsCard';
import {
    formatUsdMicros,
    type GuardrailStatus,
    type ProviderKeySummary,
    type PushSubscriptionSummary,
    type SpendSummary,
} from '@/types/pulse';

interface SettingsPanelProps {
    providerKeys: ProviderKeySummary[];
    pushSubscriptions: PushSubscriptionSummary[];
    vapidPublicKey: string | null;
    ownerEmail: string | null;
    spend: SpendSummary;
    guardrails: GuardrailStatus;
}

export function SettingsPanel({
    providerKeys,
    pushSubscriptions,
    vapidPublicKey,
    ownerEmail,
    spend,
    guardrails,
}: SettingsPanelProps) {
    return (
        <div className="grid gap-5 lg:grid-cols-2">
            <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                <div>
                    <h2 className="text-sm font-semibold text-white">Encrypted LLM Provider Keys</h2>
                    <p className="mt-1 text-xs text-zinc-400">
                        Keys are encrypted at rest with <code>APP_KEY</code> and never serialized back to the browser.
                    </p>
                </div>

                <Form
                    action="/providers"
                    method="post"
                    resetOnSuccess
                    className="flex flex-col gap-2.5 rounded-xl border border-zinc-800 bg-zinc-950 p-3.5"
                >
                    {({ errors, processing }) => (
                        <>
                            <div className="grid gap-2 sm:grid-cols-2">
                                <select
                                    name="provider"
                                    defaultValue="openrouter"
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-2 text-xs text-white focus:border-zinc-600 focus:outline-none"
                                >
                                    <option value="openrouter">OpenRouter</option>
                                    <option value="anthropic">Anthropic</option>
                                    <option value="openai">OpenAI</option>
                                    <option value="google">Google Gemini</option>
                                    <option value="custom">Custom OpenAI-compatible</option>
                                </select>
                                <input
                                    name="label"
                                    placeholder="Label (e.g. Personal OpenRouter)"
                                    required
                                    className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                                />
                            </div>
                            {errors.label && <p className="text-xs text-rose-400">{errors.label}</p>}

                            <input
                                name="api_key"
                                type="password"
                                placeholder="API Key"
                                required
                                className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                            />
                            {errors.api_key && <p className="text-xs text-rose-400">{errors.api_key}</p>}

                            <input
                                name="base_url"
                                placeholder="Optional Base URL (required for Custom)"
                                className="rounded-lg border border-zinc-800 bg-zinc-900 px-2.5 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                            />
                            {errors.base_url && <p className="text-xs text-rose-400">{errors.base_url}</p>}

                            <button
                                type="submit"
                                disabled={processing}
                                className="rounded-lg bg-white px-3.5 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                            >
                                {processing ? 'Encrypting...' : 'Add Provider Key'}
                            </button>
                        </>
                    )}
                </Form>

                <div className="flex flex-col gap-2">
                    {providerKeys.length === 0 ? (
                        <p className="rounded-xl border border-dashed border-zinc-800 p-4 text-center text-xs text-zinc-500">
                            No provider keys configured yet. Add an OpenRouter or direct API key above.
                        </p>
                    ) : (
                        providerKeys.map((key) => (
                            <div
                                key={key.id}
                                className="flex items-center justify-between gap-3 rounded-xl border border-zinc-800 bg-zinc-950/70 px-3.5 py-2.5"
                            >
                                <div className="min-w-0">
                                    <div className="flex items-center gap-2">
                                        <span className="truncate text-sm font-medium text-white">{key.label}</span>
                                        <span className="rounded bg-zinc-800 px-1.5 py-0.5 text-[11px] text-zinc-300 uppercase">
                                            {key.provider}
                                        </span>
                                    </div>
                                    {key.base_url && <p className="truncate text-xs text-zinc-500">{key.base_url}</p>}
                                </div>
                                <button
                                    type="button"
                                    onClick={() => router.delete(`/providers/${key.id}`)}
                                    className="rounded-lg bg-zinc-800 px-2.5 py-1 text-xs text-rose-300 transition hover:bg-zinc-700"
                                >
                                    Remove
                                </button>
                            </div>
                        ))
                    )}
                </div>
            </section>

            <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5">
                <div className="flex items-center justify-between">
                    <div>
                        <h2 className="text-sm font-semibold text-white">Token & Spend Ledger</h2>
                        <p className="mt-1 text-xs text-zinc-400">Exact recorded usage across all specialist bots.</p>
                    </div>
                    <div className="text-right">
                        <div className="text-lg font-semibold text-emerald-300">
                            {formatUsdMicros(spend.total_cost_usd_micros)}
                        </div>
                        <div className="text-[11px] text-zinc-400">
                            {spend.total_input_tokens.toLocaleString()} in ·{' '}
                            {spend.total_cached_tokens.toLocaleString()} cached ·{' '}
                            {spend.total_output_tokens.toLocaleString()} out
                        </div>
                    </div>
                </div>

                <div className="flex flex-col gap-2">
                    {spend.per_bot.map((row) => (
                        <div
                            key={row.bot_id}
                            className="flex items-center justify-between rounded-xl border border-zinc-800 bg-zinc-950/70 px-3.5 py-2.5"
                        >
                            <div>
                                <div className="text-sm font-medium text-white">{row.bot_name}</div>
                                <div className="text-xs text-zinc-500">
                                    {row.message_count} replies · {row.input_tokens.toLocaleString()} in /{' '}
                                    {row.output_tokens.toLocaleString()} out
                                </div>
                            </div>
                            <span className="text-sm font-semibold text-zinc-200">
                                {formatUsdMicros(row.cost_usd_micros)}
                            </span>
                        </div>
                    ))}
                </div>
            </section>

            <GuardrailsCard guardrails={guardrails} />

            <PushNotificationsCard
                pushSubscriptions={pushSubscriptions}
                vapidPublicKey={vapidPublicKey}
                ownerEmail={ownerEmail}
            />
        </div>
    );
}
