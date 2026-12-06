// Web push in the browser: subscribe this browser for reminders, or stop.
// The subscription is the device token the server sends to (pet-api's
// WebPushSubscription); the service worker (public/sw.js) shows the message.
import type { Api } from "./api";
import type { Device } from "./rules";

/** Why this browser can't take reminders, or undefined when it can. */
export function pushUnsupported(): string | undefined {
  if (!("serviceWorker" in navigator) || !("PushManager" in window) || !("Notification" in window)) {
    return "This browser can't show reminders.";
  }
  if (Notification.permission === "denied") return "Notifications are blocked for vox.pet in this browser's settings.";
  return undefined;
}

/** The base64url VAPID key as the bytes `pushManager.subscribe` wants. */
export function keyBytes(b64url: string): Uint8Array<ArrayBuffer> {
  const b64 = b64url.replace(/-/g, "+").replace(/_/g, "/").padEnd(Math.ceil(b64url.length / 4) * 4, "=");
  const raw = atob(b64);
  const out = new Uint8Array(new ArrayBuffer(raw.length));
  for (let i = 0; i < raw.length; i++) out[i] = raw.charCodeAt(i);
  return out;
}

async function registration(): Promise<ServiceWorkerRegistration | undefined> {
  return (await navigator.serviceWorker.getRegistration()) ?? undefined;
}

/** This browser's current subscription as a device, if any. */
export async function currentDevice(): Promise<Device | undefined> {
  const sub = await (await registration())?.pushManager.getSubscription();
  return sub ? { platform: "web_push", token: JSON.stringify(sub.toJSON()) } : undefined;
}

/** Asks for permission, subscribes and registers this browser. */
export async function subscribe(api: Api): Promise<void> {
  const { web_push_key } = await api.pushConfig();
  if (!web_push_key) throw new Error("Reminders aren't switched on for this server yet.");
  const reg = await registration();
  if (!reg) throw new Error("Reminders need the installed site (its service worker isn't running).");
  if ((await Notification.requestPermission()) !== "granted") throw new Error("Notifications weren't allowed.");
  const sub =
    (await reg.pushManager.getSubscription()) ??
    (await reg.pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: keyBytes(web_push_key) }));
  await api.addDevice({ platform: "web_push", token: JSON.stringify(sub.toJSON()) });
}

/** Stops reminders in this browser. */
export async function unsubscribe(api: Api): Promise<void> {
  const reg = await registration();
  const sub = await reg?.pushManager.getSubscription();
  if (!sub) return;
  await api.removeDevice({ platform: "web_push", token: JSON.stringify(sub.toJSON()) }).catch(() => undefined);
  await sub.unsubscribe();
}

/** Minutes after midnight as "HH:MM", and back. */
export const hhmm = (m: number) => `${String(Math.floor(m / 60)).padStart(2, "0")}:${String(m % 60).padStart(2, "0")}`;
export function minutes(t: string): number | undefined {
  const m = /^(\d{2}):(\d{2})$/.exec(t);
  if (!m) return undefined;
  const v = Number(m[1]) * 60 + Number(m[2]);
  return v < 1440 ? v : undefined;
}
