import { router } from '@inertiajs/react';
import { useState } from 'react';
import type { PushSubscriptionSummary } from '@/types/pulse';

interface PushNotificationsCardProps {
    pushSubscriptions: PushSubscriptionSummary[];
    vapidPublicKey: string | null;
    ownerEmail: string | null;
}

function urlBase64ToUint8Array(base64String: string): Uint8Array<ArrayBuffer> {
    const padding = '='.repeat((4 - (base64String.length % 4)) % 4);
    const base64 = (base64String + padding).replace(/-/g, '+').replace(/_/g, '/');
    const raw = window.atob(base64);
    const output = new Uint8Array(new ArrayBuffer(raw.length));
    for (let i = 0; i < raw.length; i++) {
        output[i] = raw.charCodeAt(i);
    }
    return output;
}

function bufferToBase64Url(buffer: ArrayBuffer | null): string {
    if (!buffer) return '';
    const bytes = new Uint8Array(buffer);
    let binary = '';
    for (const byte of bytes) {
        binary += String.fromCharCode(byte);
    }
    return window.btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/, '');
}

function defaultDeviceLabel(): string {
    const ua = navigator.userAgent;
    if (/iPhone|iPad/i.test(ua)) return 'iOS PWA';
    if (/Macintosh/i.test(ua)) return 'Mac Browser';
    if (/Android/i.test(ua)) return 'Android PWA';
    return 'Browser Device';
}

export function PushNotificationsCard({ pushSubscriptions, vapidPublicKey, ownerEmail }: PushNotificationsCardProps) {
    const [deviceLabel, setDeviceLabel] = useState(
        typeof navigator !== 'undefined' ? defaultDeviceLabel() : 'Browser Device',
    );
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState<string | null>(null);

    const pushSupported =
        typeof window !== 'undefined' &&
        'serviceWorker' in navigator &&
        'PushManager' in window &&
        'Notification' in window;

    const enableOnDevice = async () => {
        if (!vapidPublicKey) return;
        setBusy(true);
        setError(null);
        try {
            const permission = await Notification.requestPermission();
            if (permission !== 'granted') {
                setError('Notification permission was not granted.');
                setBusy(false);
                return;
            }

            const registration = await navigator.serviceWorker.ready;
            let subscription = await registration.pushManager.getSubscription();
            if (!subscription) {
                subscription = await registration.pushManager.subscribe({
                    userVisibleOnly: true,
                    applicationServerKey: urlBase64ToUint8Array(vapidPublicKey),
                });
            }

            const p256dh = bufferToBase64Url(subscription.getKey('p256dh'));
            const auth = bufferToBase64Url(subscription.getKey('auth'));

            router.post(
                '/push-subscriptions',
                {
                    device_label: deviceLabel.trim() || defaultDeviceLabel(),
                    endpoint: subscription.endpoint,
                    p256dh,
                    auth,
                },
                {
                    preserveScroll: true,
                    onFinish: () => setBusy(false),
                    onError: (errors) => {
                        setError(errors.endpoint ?? 'Failed to save push subscription.');
                    },
                },
            );
        } catch (err) {
            setError(err instanceof Error ? err.message : 'Unable to enable push notifications.');
            setBusy(false);
        }
    };

    return (
        <section className="flex flex-col gap-4 rounded-2xl border border-zinc-800 bg-zinc-900/60 p-5 lg:col-span-2">
            <div className="flex flex-wrap items-start justify-between gap-3">
                <div>
                    <h2 className="text-sm font-semibold text-white">PWA Web Push & Access</h2>
                    <p className="mt-1 text-xs text-zinc-400">
                        Push alerts fire only when a bot pauses for approval or finishes a scheduled routine.
                    </p>
                </div>
                {ownerEmail && (
                    <span className="rounded-full border border-emerald-500/30 bg-emerald-500/10 px-2.5 py-1 text-[11px] font-medium text-emerald-200">
                        exe.dev: {ownerEmail}
                    </span>
                )}
            </div>

            {!vapidPublicKey ? (
                <div className="rounded-xl border border-zinc-800 bg-zinc-950 p-4 text-xs text-zinc-400">
                    Set <code className="text-zinc-200">VAPID_PUBLIC_KEY</code> and{' '}
                    <code className="text-zinc-200">VAPID_PRIVATE_KEY</code> in{' '}
                    <code className="text-zinc-200">.env</code> by running{' '}
                    <code className="text-emerald-300">pulse pulse:vapid-keys</code> to enable push notifications.
                </div>
            ) : (
                <div className="flex flex-wrap items-center gap-2.5 rounded-xl border border-zinc-800 bg-zinc-950 p-3.5">
                    <input
                        value={deviceLabel}
                        onChange={(event) => setDeviceLabel(event.target.value)}
                        placeholder="Device label (e.g. Robert's iPhone)"
                        className="min-w-48 flex-1 rounded-lg border border-zinc-800 bg-zinc-900 px-3 py-2 text-xs text-white placeholder:text-zinc-500 focus:border-zinc-600 focus:outline-none"
                    />
                    <button
                        type="button"
                        disabled={!pushSupported || busy}
                        onClick={() => void enableOnDevice()}
                        className="rounded-lg bg-white px-3.5 py-2 text-xs font-semibold text-zinc-950 transition hover:bg-zinc-200 disabled:opacity-50"
                    >
                        {busy ? 'Subscribing...' : 'Enable Push on This Device'}
                    </button>
                    {pushSubscriptions.length > 0 && (
                        <button
                            type="button"
                            onClick={() => router.post('/push-subscriptions/test', {}, { preserveScroll: true })}
                            className="rounded-lg border border-zinc-700 bg-zinc-900 px-3 py-2 text-xs font-medium text-zinc-200 transition hover:bg-zinc-800"
                        >
                            Send Test Push
                        </button>
                    )}
                </div>
            )}

            {error && <p className="text-xs text-rose-400">{error}</p>}

            <div className="flex flex-col gap-2">
                {pushSubscriptions.length === 0 ? (
                    <p className="rounded-xl border border-dashed border-zinc-800 p-4 text-center text-xs text-zinc-500">
                        No devices subscribed to Web Push yet. On iPhone, install Pulse via Share → Add to Home Screen
                        first.
                    </p>
                ) : (
                    pushSubscriptions.map((sub) => (
                        <div
                            key={sub.id}
                            className="flex items-center justify-between gap-3 rounded-xl border border-zinc-800 bg-zinc-950/70 px-3.5 py-2.5"
                        >
                            <div className="min-w-0">
                                <div className="truncate text-sm font-medium text-white">{sub.device_label}</div>
                                <div className="truncate font-mono text-[11px] text-zinc-500">{sub.endpoint}</div>
                            </div>
                            <button
                                type="button"
                                onClick={() => router.delete(`/push-subscriptions/${sub.id}`, { preserveScroll: true })}
                                className="shrink-0 rounded-lg bg-zinc-800 px-2.5 py-1 text-xs text-rose-300 transition hover:bg-zinc-700"
                            >
                                Remove
                            </button>
                        </div>
                    ))
                )}
            </div>
        </section>
    );
}
