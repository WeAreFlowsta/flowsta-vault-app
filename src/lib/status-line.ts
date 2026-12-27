/**
 * The one status line at the foot of the menu. The three lights (online,
 * Holochain, devices) become one line: "All working" when they are, and
 * otherwise the color and the words of the one that matters most. A press
 * opens all three.
 */

export type Tone = "ok" | "busy" | "warn" | "bad" | "off";

export interface Lights {
  connection: "online" | "dht-only" | "offline";
  conductor: "stopped" | "starting" | "ready" | "error";
  /** The person's records answer (a few minutes after the conductor is ready). */
  cellsReady: boolean;
  /** What the devices light says, and its color. */
  devices: { label: string; color: "green" | "grey" | "amber" };
}

/** What the devices light says. Until it is read: still being counted. */
export type DevicesLight = Lights["devices"];
export const DEVICES_UNREAD: DevicesLight = { label: "Checking devices", color: "grey" };

export interface StatusLine {
  tone: Tone;
  words: string;
}

/** What the Holochain light says by itself. */
export function holochainLight(l: Pick<Lights, "conductor" | "cellsReady">): StatusLine {
  if (l.conductor === "error") return { tone: "bad", words: "Holochain stopped" };
  if (l.conductor === "starting") return { tone: "busy", words: "Starting up" };
  if (l.conductor === "stopped") return { tone: "off", words: "Holochain is off" };
  return l.cellsReady ? { tone: "ok", words: "Holochain" } : { tone: "busy", words: "Starting up" };
}

/** What the online light says by itself. */
export function onlineLight(connection: Lights["connection"]): StatusLine {
  if (connection === "offline") return { tone: "bad", words: "Offline" };
  if (connection === "dht-only") return { tone: "warn", words: "Flowsta's servers cannot be reached" };
  return { tone: "ok", words: "Online" };
}

/**
 * The one line. What is wrong comes before what is only slow: stopped, then
 * offline, then starting up, then a server out of reach, then a device that
 * needs a look. Devices still being counted are not a thing gone wrong.
 */
export function statusLine(l: Lights): StatusLine {
  const hc = holochainLight(l);
  const net = onlineLight(l.connection);
  if (hc.tone === "bad" || hc.tone === "off") return hc;
  if (net.tone === "bad") return net;
  if (hc.tone === "busy") return hc;
  if (net.tone === "warn") return net;
  if (l.devices.color === "amber") return { tone: "warn", words: l.devices.label };
  return { tone: "ok", words: "All working" };
}
