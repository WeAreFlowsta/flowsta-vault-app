import { $, component$, Slot, useStore, useSignal, type QRL } from "@builder.io/qwik";
import { StillWorking } from "~/components/ui/StillWorking";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { DateField } from "~/components/ui/DateField";
import { utcToday } from "~/lib/calendar";
import { DropDown } from "~/components/ui/DropDown";
import { PersonField } from "~/components/ui/PersonField";
import { Picture } from "~/components/ui/Picture";
import { fullDid, type KnownPerson, type Person } from "~/lib/agreements";
import { identityOf } from "~/lib/builder";
import { isValidEmail } from "~/lib/email";
import { nameOfFound } from "~/lib/people";
import { lastDay } from "~/lib/teams";

/** Someone on the list to invite: where the invite goes, and how the page names them. */
interface Invited {
  to: string;
  name: string;
  line: string;
  /** Their identity, for the picture; null for an email address. */
  did: string | null;
  role: string;
}

/**
 * Invite people to a team, several in one go: each by username, permanent
 * ID, or email when they may not have a Vault yet, with a role each where
 * the team has more than one. They accept in their own Vault; nobody is
 * added without their own signature. The default slot stands under the
 * page while the list is empty (the team's link).
 */
export const InviteToTeam = component$<{
  team: string;
  title: string;
  /** Who can be a member, in the team's own words, where its agreement says. */
  whoCanBe: string | null;
  roles: string[];
  /** The people this person knows, offered to add with one press. */
  known: KnownPerson[];
  /** Who is in the team already. */
  inTeam: string[];
  /** The names the invites went to; null when nothing was sent. */
  onDone$: QRL<(sent: string[] | null, emailed: number) => void>;
}>(({ team, title, whoCanBe, roles, known, inTeam, onDone$ }) => {
  const typed = useSignal("");
  const list = useStore<{ all: Invited[] }>({ all: [] });
  const busy = useSignal(false);
  const failed = useSignal<string | null>(null);
  const until = useSignal("");
  const first = roles.includes("member") ? "member" : (roles[0] ?? "");

  const add = $(async () => {
    // An identity is taken with or without "did:flowsta:" in front.
    const who = identityOf(typed.value) ?? typed.value.trim();
    if (busy.value || !who) return;
    busy.value = true;
    failed.value = null;
    try {
      let next: Invited;
      if (isValidEmail(who)) {
        next = { to: who, name: who, line: "Gets an email with the invite", did: null, role: first };
      } else {
        const pasted = who.startsWith("did:flowsta:");
        const found = await invoke<Person | null>("find_person", { who }).catch((e) => {
          if (pasted) return null;
          throw e;
        });
        if (found?.is_me) throw "That is you. You are in the team already.";
        if (!found && !pasted) throw `Nobody has the username ${who.replace(/^@/, "")}.`;
        const did = found?.did ?? who;
        if (inTeam.includes(did)) throw "They are in the team already.";
        next = { to: did, name: (found && nameOfFound(found)) || fullDid(did), line: found && nameOfFound(found) ? fullDid(did) : "No name is known for this ID", did, role: first };
      }
      if (list.all.some((one) => one.to === next.to)) throw "They are on the list already.";
      list.all = [...list.all, next];
      typed.value = "";
    } catch (e) {
      failed.value = String(e);
    }
    busy.value = false;
  });

  const send = $(async () => {
    if (busy.value || list.all.length === 0) return;
    busy.value = true;
    failed.value = null;
    const sent: string[] = [];
    let emailed = 0;
    for (const one of [...list.all]) {
      try {
        const day = until.value ? lastDay(until.value, Date.now()) : null;
        if (until.value && day === null) throw "Choose a last day that has not passed yet.";
        const byEmail = await invoke<boolean>("team_invite", { team, who: one.to, role: one.role, until: day });
        if (byEmail) emailed += 1;
        sent.push(one.name);
        // What was sent leaves the list, so a second press never sends it twice.
        list.all = list.all.filter((other) => other.to !== one.to);
      } catch (e) {
        failed.value = `${one.name}: ${String(e)}`;
        break;
      }
    }
    void invoke("agreements_deliver_now").catch(() => {});
    busy.value = false;
    if (list.all.length === 0) await onDone$(sent, emailed);
  });

  const offered = known.filter((person) => !inTeam.includes(person.did) && !list.all.some((one) => one.to === person.did));

  return (
    <div class="flex flex-col gap-5" data-testid="team-invite">
      <div class="flex flex-col gap-3">
        <button
          type="button"
          class="v-focus -ml-1 inline-flex min-h-9 items-center gap-1 self-start rounded-full pr-3 text-[15px] font-semibold text-fg-2 hover:text-fg"
          data-testid="team-invite-back"
          disabled={busy.value}
          onClick$={() => onDone$(null, 0)}
        >
          <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
            <path d="M15 5l-7 7 7 7" />
          </svg>
          {title || "The team"}
        </button>
        <h1 class="m-0 text-[clamp(30px,4vw,40px)] font-bold leading-tight tracking-[-0.03em] text-fg">Invite people</h1>
        {whoCanBe && (
          <span class="text-[15.5px] text-fg-2 [overflow-wrap:anywhere]" data-testid="team-invite-who-can-be">{`Who can be a member: \u201c${whoCanBe}\u201d.`}</span>
        )}
      </div>
      <StillWorking when={busy.value} />
      {failed.value && (
        <Alert tone="warn" title="Not yet" data-testid="team-invite-failed">
          {failed.value}
        </Alert>
      )}
      {list.all.length > 0 && (
        <section class="v-card v-rows flex flex-col rounded-3xl px-3.5 py-2" data-testid="team-invite-list">
          {list.all.map((one) => {
            const to = one.to;
            return (
              <div key={one.to} class="v-row relative flex flex-wrap items-center gap-[15px] px-3.5 py-[13px]" data-testid="team-invite-row">
                {one.did ? (
                  <Picture id={one.did} size={48} label="" />
                ) : (
                  <span class="flex h-12 w-12 shrink-0 items-center justify-center rounded-full bg-inset text-fg-2">
                    <svg aria-hidden="true" width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round">
                      <path d="M4 6h16v12H4zM4 7l8 6 8-6" />
                    </svg>
                  </span>
                )}
                <span class="flex min-w-0 flex-[1_1_200px] flex-col">
                  <b class="text-[16.5px] font-semibold text-fg [overflow-wrap:anywhere]">{one.name}</b>
                  <span class="break-all text-[13.5px] text-fg-2">{one.line}</span>
                </span>
                {roles.length > 1 && (
                  <DropDown
                    label={`Role for ${one.name}`}
                    shape="pill"
                    value={one.role}
                    choices={roles.map((role) => ({ value: role, label: role[0].toUpperCase() + role.slice(1) }))}
                    onPick$={(value) => {
                      list.all = list.all.map((other) => (other.to === to ? { ...other, role: value } : other));
                    }}
                    data-testid="team-invite-role"
                  />
                )}
                <button
                  type="button"
                  class="v-focus inline-flex h-10 w-10 shrink-0 items-center justify-center rounded-full text-fg-2 hover:bg-hover hover:text-fg"
                  aria-label={`Take ${one.name} out`}
                  title="Take out"
                  disabled={busy.value}
                  data-testid="team-invite-remove"
                  onClick$={() => (list.all = list.all.filter((other) => other.to !== to))}
                >
                  <svg aria-hidden="true" width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round">
                    <path d="M6 6l12 12M18 6L6 18" />
                  </svg>
                </button>
              </div>
            );
          })}
        </section>
      )}
      <section class="v-card flex flex-col gap-3 rounded-3xl px-7 pb-[26px] pt-6 max-sm:px-[18px] max-sm:py-5" data-testid="team-invite-add">
        <h2 class="m-0 text-[17px] font-semibold text-fg">{list.all.length > 0 ? "Add another person" : "Who do you want to invite?"}</h2>
        <form class="flex flex-wrap items-start gap-2.5" preventdefault:submit onSubmit$={add}>
          <div class="min-w-0 flex-[1_1_260px]">
            <PersonField
              label="Username, email or permanent ID"
              value={typed.value}
              placeholder="Username, email or permanent ID"
              email
              mine="That is you. You are in the team already."
              onInput$={(v) => (typed.value = v)}
              data-testid="team-invite-who"
            />
          </div>
          <div class="pt-[30px]">
            <Button type="submit" kind={list.all.length > 0 ? "secondary" : "primary"} size={50} disabled={busy.value || !typed.value.trim()} data-testid="team-invite-add-one">
              Add
            </Button>
          </div>
        </form>
        {offered.length > 0 && (
          <div class="flex flex-wrap gap-2" role="group" aria-label="People you know" data-testid="team-invite-known">
            {offered.map((person) => (
              <button
                key={person.did}
                type="button"
                class="v-focus flex min-h-[46px] items-center gap-2.5 rounded-full py-1 pl-[7px] pr-[18px] text-[15px] font-medium text-fg shadow-[inset_0_0_0_1px_var(--v-inset-line)] hover:shadow-[inset_0_0_0_1px_var(--v-fg-2)]"
                onClick$={() => {
                  const name = person.username ? `@${person.username}` : fullDid(person.did);
                  list.all = [...list.all, { to: person.did, name, line: person.username ? fullDid(person.did) : "No name is known for this ID", did: person.did, role: first }];
                }}
              >
                <Picture id={person.did} size={34} label="" />
                <span class="max-w-[22ch] truncate">{person.username ? `@${person.username}` : fullDid(person.did)}</span>
              </button>
            ))}
          </div>
        )}
      </section>
      {list.all.length > 0 && (
        <section class="v-card flex flex-col gap-2 rounded-3xl px-7 py-5 max-sm:px-[18px]" data-testid="team-invite-until">
          <DateField
            label="Their last day in the team (UTC). Leave empty for no last day."
            value={until.value}
            first={utcToday()}
            data-testid="team-invite-until-day"
            onPick$={(value) => {
              until.value = value;
            }}
          />
        </section>
      )}
      {list.all.length > 0 ? (
        <div class="flex flex-wrap justify-end gap-3 max-[700px]:[&>button]:flex-1">
          <Button size={50} disabled={busy.value} data-testid="team-invite-cancel" onClick$={() => onDone$(null, 0)}>
            Cancel
          </Button>
          <Button kind="primary" size={50} disabled={busy.value} data-testid="team-invite-send" onClick$={send}>
            {busy.value ? "Sending…" : list.all.length > 1 ? `Send ${list.all.length} invites` : "Send invite"}
          </Button>
        </div>
      ) : (
        <Slot />
      )}
    </div>
  );
});
