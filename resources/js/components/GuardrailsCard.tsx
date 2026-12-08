import { Form, router } from '@inertiajs/react';
import { formatUsdMicros, type GuardrailStatus } from '@/types/pulse';

interface GuardrailsCardProps {
    guardrails: GuardrailStatus;
}

function microsToInputValue(micros: number | null): string {
    if (micros === null || micros <= 0) return '';
    return (micros / 1_000_000).toFixed(2);
}

export function GuardrailsCard({ guardrails }: GuardrailsCardProps) {
    return (
        <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5 lg:col-span-2">
            <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                    <h2 className="text-sm font-semibold text-white">Spend Circuit Breakers & Kill Switch</h2>
                    <p className="mt-1 text-xs text-zinc-400">
                        Hard limits enforced deterministically in Rust before every LLM call. Blank means uncapped.
                    </p>
                </div>

                <button
                    type="button"
                    onClick={() => router.post('/settings/kill-switch', {}, { preserveScroll: true })}
                    className={`rounded-lg px-3 py-1.5 text-xs font-semibold transition ${
                        guardrails.routines_paused
                            ? 'bg-emerald-500 text-zinc-950 hover:bg-emerald-400'
                            : 'border border-rose-500/40 bg-rose-500/15 text-rose-200 hover:bg-rose-500/25'
                    }`}
                >
                    {guardrails.routines_paused ? 'Resume Scheduled Routines' : 'Kill Switch: Pause All Routines'}
                </button>
            </div>

            <div className="grid gap-3 sm:grid-cols-2">
                <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5">
                    <div className="text-[11px] font-medium tracking-wider text-zinc-400 uppercase">
                        Rolling 1-Hour Spend
                    </div>
                    <div className="mt-1 flex items-baseline gap-2">
                        <span className="text-base font-semibold text-white">
                            {formatUsdMicros(guardrails.hourly_spent_micros)}
                        </span>
                        <span className="text-xs text-zinc-400">
                            /{' '}
                            {guardrails.hourly_spend_cap_micros !== null
                                ? formatUsdMicros(guardrails.hourly_spend_cap_micros)
                                : 'No cap'}
                        </span>
                    </div>
                </div>

                <div className="rounded-xl border border-zinc-800 bg-zinc-950/70 p-3.5">
                    <div className="text-[11px] font-medium tracking-wider text-zinc-400 uppercase">
                        Rolling 24-Hour Spend
                    </div>
                    <div className="mt-1 flex items-baseline gap-2">
                        <span className="text-base font-semibold text-white">
                            {formatUsdMicros(guardrails.daily_spent_micros)}
                        </span>
                        <span className="text-xs text-zinc-400">
                            /{' '}
                            {guardrails.daily_spend_cap_micros !== null
                                ? formatUsdMicros(guardrails.daily_spend_cap_micros)
                                : 'No cap'}
                        </span>
                    </div>
                </div>
            </div>

            <Form
                action="/settings/guardrails"
                method="patch"
                className="grid gap-3 rounded-xl border border-zinc-800 bg-zinc-950 p-3.5 sm:grid-cols-3"
            >
                {({ errors, processing }) => (
                    <>
                        <div className="flex flex-col gap-1">
                            <label className="text-[11px] font-medium text-zinc-400">Hourly cap (USD)</label>
                            <input
                                name="hourly_spend_cap_usd"
                                defaultValue={microsToInputValue(guardrails.hourly_spend_cap_micros)}
                                placeholder="e.g. 5.00"
                                className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                            />
                            {errors.hourly_spend_cap_usd && (
                                <p className="text-xs text-rose-400">{errors.hourly_spend_cap_usd}</p>
                            )}
                        </div>

                        <div className="flex flex-col gap-1">
                            <label className="text-[11px] font-medium text-zinc-400">Daily 24h cap (USD)</label>
                            <input
                                name="daily_spend_cap_usd"
                                defaultValue={microsToInputValue(guardrails.daily_spend_cap_micros)}
                                placeholder="e.g. 20.00"
                                className="rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                            />
                            {errors.daily_spend_cap_usd && (
                                <p className="text-xs text-rose-400">{errors.daily_spend_cap_usd}</p>
                            )}
                        </div>

                        <div className="flex items-end">
                            <button
                                type="submit"
                                disabled={processing}
                                className="w-full rounded-lg bg-white px-3.5 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                            >
                                {processing ? 'Saving...' : 'Save Spend Caps'}
                            </button>
                        </div>
                    </>
                )}
            </Form>
        </section>
    );
}
