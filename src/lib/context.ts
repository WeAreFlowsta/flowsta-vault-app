import { createContextId, type QRL, type Signal } from "@builder.io/qwik";
import type { Progress, Said } from "./your-data";
import type { ConnectionStatus } from "~/components/vault/StatusIndicator";

export const connectionStatusContext =
  createContextId<Signal<ConnectionStatus>>("app.connectionStatus");

export const autoLockContext =
  createContextId<Signal<number>>("app.autoLockMinutes");

/**
 * App-wide signatures store. The dashboard layout fetches signatures once
 * on conductor-ready + once after auto-link completes, and provides the
 * result here so Overview / Sign It / View All can all read the same signal
 * without re-triggering work on each navigation.
 */
export interface SignaturesStore {
  signatures: Signal<any[]>;
  loaded: Signal<boolean>;
  refreshing: Signal<boolean>;
  /** Force a fresh fetch (e.g. after sign / revoke / thumbnail edit). */
  refresh: QRL<() => Promise<void>>;
}

export const signaturesContext =
  createContextId<SignaturesStore>("app.signatures");

/**
 * Files queued by the OS file-explorer integration ("Sign with Flowsta
 * Vault" right-click) waiting to be handed off to the Sign It page. The
 * layout drains the Rust queue into this signal; the Sign It page reads it
 * and clears it once consumed.
 */
export const pendingSignPathsContext =
  createContextId<Signal<string[]>>("app.pendingSignPaths");

/**
 * What the menu's devices light says, for a page that says it too (Home's
 * band: "2 devices in sync"). The layout keeps it.
 */
export const devicesLightContext =
  createContextId<Signal<{ label: string; color: string }>>("app.devicesLight");

/**
 * The person's plan and this month's count, as the layout last learned it
 * (kept from the last time when offline). Null until known.
 */
export const planContext =
  createContextId<Signal<{ tier: string; used: number; limit: number; resetsAt?: string | null } | null>>("app.plan");

/**
 * An export or an import that is going, and how the last one ended. The
 * layout keeps it, so a person can look at other pages meanwhile and still
 * finds it, and what it says, on Your Data.
 */
export interface DataWork {
  working: "export" | "import" | null;
  progress: Progress | null;
  said: Said | null;
}
export const dataWorkContext = createContextId<DataWork>("app.dataWork");
