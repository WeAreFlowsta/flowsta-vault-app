/** What a team's page asks the Vault. A development build answers the example pages itself: /style/teams/?state=new and /style/team/?part=agreement */
import { invoke } from "@tauri-apps/api/core";

export async function askPage<T>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (import.meta.env.DEV && location.pathname.startsWith("/style/")) return (await import("./team-page-sample")).sampleAnswer(command, args) as T;
  return invoke<T>(command, args);
}
