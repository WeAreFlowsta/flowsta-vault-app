/**
 * Settings, General: four quiet lists. Email, password and the websites
 * that knocked open in place; everything else acts at once. What a row
 * says is worked out in ~/lib/settings; what it does is done by the page
 * (routes/settings).
 */
import { $, component$, useSignal, type QRL } from "@builder.io/qwik";
import { Strength } from "~/components/door/PasswordBox";
import { PasswordField } from "~/components/common/PasswordField";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Card, SectionLabel } from "~/components/ui/Card";
import { Dialog } from "~/components/ui/Dialog";
import { DropDown } from "~/components/ui/DropDown";
import { Field } from "~/components/ui/Field";
import { LineIcon } from "~/components/ui/LineIcon";
import { Acts, OpenRow } from "~/components/ui/OpenRow";
import { Row, RowNote, Rows, RowTitle } from "~/components/ui/Row";
import { StillWorking } from "~/components/ui/StillWorking";
import { Switch } from "~/components/ui/Switch";
import { Tabs } from "~/components/ui/Tabs";
import { hostOf } from "~/lib/connections";
import { AUTO_LOCK, emailProblem, knockLine, knocksLine, passwordProblem, type KnockingSite, type Updates } from "~/lib/settings";
import { THEME_CHOICES, THEME_LABEL, type ThemeChoice } from "~/lib/theme";

export type SettingsPart = "email" | "password" | "knocks";

/** Each thing of its own: one that takes a while never holds up another. */
export type Going = Partial<Record<SettingsPart | "leave" | "findable" | "messages" | "days" | "lock" | "hidden" | "start" | "updates", boolean>>;

export interface GeneralProps {
  now: number;
  /** The row that is open. */
  open: SettingsPart | null;
  onOpen$: QRL<(part: SettingsPart) => void>;
  /** The identity is this Vault's own: only then is its email changed here. */
  own: boolean;
  email: string;
  /** The address waiting for its link to be opened. */
  pendingEmail: string | null;
  /** What went wrong with the row that is open, or the dialog. */
  problem: string;
  /** What is being changed right now, each by its own name. */
  going: Going;
  /** Resolves true once it is done, and the form is emptied. */
  onEmail$: QRL<(next: string) => Promise<boolean>>;
  onEmailAgain$: QRL<() => void>;
  onEmailKeep$: QRL<() => void>;
  onPassword$: QRL<(now: string, next: string) => Promise<boolean>>;
  /** The username people find this person by; null for none yet. */
  username: string | null;
  findable: boolean;
  onFindable$: QRL<(on: boolean) => void>;
  /** Null while it is not known; `messagesUnread` once reading it failed. */
  messages: { on: boolean; possible: boolean } | null;
  messagesUnread: boolean;
  onMessages$: QRL<(on: boolean) => void>;
  /** The days this person signed agreements, on their public profile; null while it is not known. */
  days: { on: boolean; waiting: boolean } | null;
  onDays$: QRL<(on: boolean) => void>;
  autoLock: number;
  onAutoLock$: QRL<(minutes: number) => void>;
  /** Null where the system cannot do it. */
  hidden: boolean | null;
  onHidden$: QRL<(on: boolean) => void>;
  knocks: KnockingSite[];
  onClear$: QRL<(origin: string) => void>;
  look: ThemeChoice;
  onLook$: QRL<(look: ThemeChoice) => void>;
  autostart: boolean;
  onAutostart$: QRL<(on: boolean) => void>;
  updates: Updates | null;
  onUpdates$: QRL<(on: boolean) => void>;
  /** A new version also installs when the Vault is quit (not on Linux). */
  onQuit: boolean;
  /** How many identities this device holds. */
  identities: number;
  /** What this person is called, for "Remove". */
  name: string;
  asking: "remove" | "erase" | null;
  onAsk$: QRL<(what: "remove" | "erase" | null) => void>;
  onRemove$: QRL<() => void>;
  onErase$: QRL<() => void>;
}

const LIST = "!gap-2 !px-3.5 !pb-3 !pt-[22px]";
const FORM = "flex max-w-[460px] flex-col gap-3.5";
const LABEL = "text-[15px] font-semibold text-fg";

export const General = component$<GeneralProps>((props) => {
  const [nextEmail, wrong] = [useSignal(""), useSignal("")];
  const [passwordNow, passwordNext] = [useSignal(""), useSignal("")];
  const many = props.identities > 1;
  const said = wrong.value || props.problem;
  const flip = $((part: SettingsPart) => {
    [wrong.value, nextEmail.value, passwordNow.value, passwordNext.value] = ["", "", "", ""];
    return props.onOpen$(part);
  });
  return (
    <>
      <Card class={LIST} data-testid="settings-you">
        <SectionLabel class="mx-3.5">You</SectionLabel>
        <Rows>
          {props.own && (
            <OpenRow
              key="email"
              name="Email"
              line={props.pendingEmail ? `Waiting for you to confirm ${props.pendingEmail}` : props.email || "None added"}
              open={props.open === "email"}
              onFlip$={() => flip("email")}
              data-testid="settings-email"
            >
              <LineIcon q:slot="lead" of="email" />
              {props.pendingEmail ? (
                <>
                  <p class="m-0 text-fg-2">Open the link we sent to {props.pendingEmail}. It works for 72 hours. Your Vault sees it within a minute.</p>
                  {props.problem && <Alert tone="bad" title={props.problem} data-testid="settings-problem" />}
                  <Acts>
                    <Button disabled={props.going.email} data-testid="settings-email-keep" onClick$={props.onEmailKeep$}>
                      Keep the old one
                    </Button>
                    <Button disabled={props.going.email} data-testid="settings-email-again" onClick$={props.onEmailAgain$}>
                      Send again
                    </Button>
                  </Acts>
                </>
              ) : (
                <form
                  noValidate
                  preventdefault:submit
                  class={FORM}
                  onSubmit$={async () => {
                    wrong.value = emailProblem(nextEmail.value, props.email) ?? "";
                    if (!wrong.value && (await props.onEmail$(nextEmail.value))) nextEmail.value = "";
                  }}
                >
                  <p class="m-0 text-fg-2">Flowsta writes to you here. Apps you shared it with get the new one the next time they ask.</p>
                  <Field
                    label={props.email ? "New email" : "Your email"}
                    type="email"
                    placeholder="you@example.com"
                    value={nextEmail.value}
                    error={said || undefined}
                    onInput$={(value) => {
                      [nextEmail.value, wrong.value] = [value, ""];
                    }}
                    data-testid="settings-email-new"
                  />
                  <Acts>
                    <Button type="submit" kind="primary" busy={props.going.email} disabled={!nextEmail.value} data-testid="settings-email-send">
                      Send link
                    </Button>
                  </Acts>
                </form>
              )}
            </OpenRow>
          )}
          {props.username && (
            <Switch
              key="find"
              icon="person"
              label="People can find me by my username"
              note={`Someone who types @${props.username} in their Vault finds you. A name that has been public cannot be erased everywhere`}
              on={props.findable}
              busy={props.going.findable}
              onFlip$={props.onFindable$}
              data-testid="settings-findable"
            />
          )}
          {props.own && (
            <Switch
              key="messages"
              icon="email"
              label="Messages through your public profile"
              note={props.messagesUnread ? "Flowsta could not be reached, so this is not known now. It is tried again" : props.messages && !props.messages.possible ? "Share your email address with flowsta.com first, so messages have somewhere to go" : "They reach you by email. Nobody sees your address"}
              on={!!props.messages?.on}
              busy={props.going.messages || !props.messages}
              disabled={!props.messages || (!props.messages.on && !props.messages.possible)}
              onFlip$={props.onMessages$}
              data-testid="settings-messages"
            />
          )}
          {props.own && (
            <Switch
              key="days"
              icon="agreement"
              label="Show on my public profile when I signed agreements"
              note={props.days?.waiting ? "Flowsta could not be reached. Your profile changes as soon as it can be" : "Only the day. Each proof stays on the public record either way"}
              on={!!props.days?.on}
              busy={props.going.days || !props.days}
              disabled={!props.days}
              onFlip$={props.onDays$}
              data-testid="settings-days"
            />
          )}
        </Rows>
      </Card>

      <Card class={LIST} data-testid="settings-privacy">
        <SectionLabel class="mx-3.5">Unlocking and privacy</SectionLabel>
        <Rows>
          <OpenRow key="password" name="Password" line={many ? `Unlocks ${props.name} on this device` : "Unlocks the Vault on this device"} open={props.open === "password"} onFlip$={() => flip("password")} data-testid="settings-password">
            <LineIcon q:slot="lead" of="key" />
            <form
              preventdefault:submit
              class={FORM}
              onSubmit$={async () => {
                wrong.value = passwordProblem(passwordNow.value, passwordNext.value) ?? "";
                if (!wrong.value && (await props.onPassword$(passwordNow.value, passwordNext.value))) [passwordNow.value, passwordNext.value] = ["", ""];
              }}
            >
              <div class="flex flex-col gap-[7px]">
                <label class={LABEL} for="settings-password-now">
                  Password now
                </label>
                <PasswordField
                  id="settings-password-now"
                  testId="settings-password-now"
                  autocomplete="current-password"
                  disabled={props.going.password}
                  value={passwordNow.value}
                  onInput$={(value) => {
                    [passwordNow.value, wrong.value] = [value, ""];
                  }}
                />
              </div>
              <div class="flex flex-col gap-[7px]">
                <label class={LABEL} for="settings-password-new">
                  New password
                </label>
                <PasswordField
                  id="settings-password-new"
                  testId="settings-password-new"
                  autocomplete="new-password"
                  disabled={props.going.password}
                  value={passwordNext.value}
                  onInput$={(value) => {
                    [passwordNext.value, wrong.value] = [value, ""];
                  }}
                />
                <Strength password={passwordNext.value} />
              </div>
              {said && (
                <p role="alert" class="m-0 text-sm font-medium text-bad" data-testid="settings-problem">
                  {said}
                </p>
              )}
              <p class="m-0 text-fg-2">
                {props.going.password ? "Changing it. Your Vault starts again with the new one, which can take a minute." : `Your 24 words stay the same. Your other devices${many ? " and identities" : ""} keep their own passwords.`}
              </p>
              <Acts>
                <Button type="submit" kind="primary" busy={props.going.password} disabled={!passwordNow.value || !passwordNext.value} data-testid="settings-password-change">
                  Change password
                </Button>
              </Acts>
            </form>
          </OpenRow>
          <Row key="lock" wrap>
            <LineIcon q:slot="lead" of="lock" />
            <RowTitle>Lock by itself</RowTitle>
            <RowNote>When you have not used it for a while</RowNote>
            <DropDown
              q:slot="end"
              bare
              label="Lock by itself"
              class="w-[210px] max-[640px]:w-full"
              value={String(props.autoLock)}
              choices={AUTO_LOCK}
              onPick$={(value) => props.onAutoLock$(Number(value))}
              data-testid="settings-auto-lock"
            />
          </Row>
          {props.hidden !== null && (
            <Switch
              key="hidden"
              icon="hidden"
              label="Hide the Vault from screenshots"
              note="And from screen sharing. Some programs on a Mac can still see it"
              on={props.hidden}
              busy={props.going.hidden}
              onFlip$={props.onHidden$}
              data-testid="settings-hidden"
            />
          )}
          <OpenRow
            key="knocks"
            name="Websites that tried to reach your Vault"
            line={knocksLine(props.knocks.length)}
            open={props.open === "knocks"}
            onFlip$={() => flip("knocks")}
            data-testid="settings-knocks"
          >
            <LineIcon q:slot="lead" of="link" />
            <p class="m-0 text-fg-2">Any page open in your browser can see that a Vault is here. Who you are is told only when you say yes.</p>
            {props.knocks.length > 0 && (
              <div class="flex flex-col divide-y divide-inset-line">
                {props.knocks.map((site) => (
                  <div key={site.origin} class="flex min-h-[58px] items-center gap-2.5 py-2" data-testid="settings-knock">
                    <span class="flex min-w-0 flex-1 flex-col">
                      <span class="[overflow-wrap:anywhere]">{hostOf(site.origin)}</span>
                      <span class="text-[14.5px] text-fg-2">{knockLine(site, props.now)}</span>
                    </span>
                    <Button disabled={props.going.knocks} onClick$={() => props.onClear$(site.origin)}>
                      Clear
                    </Button>
                  </div>
                ))}
              </div>
            )}
          </OpenRow>
        </Rows>
      </Card>

      <Card class={LIST} data-testid="settings-vault">
        <SectionLabel class="mx-3.5">The Vault</SectionLabel>
        <Rows>
          <Row key="look" wrap>
            <LineIcon q:slot="lead" of="look" />
            <RowTitle>Look</RowTitle>
            <RowNote>Dark, light, or the same as your device</RowNote>
            <Tabs q:slot="end" label="Look" data-testid="theme-choice" items={THEME_CHOICES.map((choice) => THEME_LABEL[choice])} active={THEME_CHOICES.indexOf(props.look)} onPick$={(i) => props.onLook$(THEME_CHOICES[i] ?? "dark")} />
          </Row>
          <Switch
            key="start"
            icon="start"
            label="Open when your device starts"
            note="In the background and locked, so it is ready when an app needs it"
            on={props.autostart}
            busy={props.going.start}
            onFlip$={props.onAutostart$}
            data-testid="settings-autostart"
          />
          {props.updates && (
            <Switch
              key="updates"
              icon="saved"
              label="Update by itself"
              note={`New versions install when you restart the Vault${props.onQuit ? " or quit it" : ""}. This is ${props.updates.version}`}
              on={props.updates.auto}
              busy={props.going.updates}
              onFlip$={props.onUpdates$}
              data-testid="settings-updates"
            />
          )}
        </Rows>
        {props.updates && (props.updates.notice || !props.updates.can_update) && (
          <div class="px-3.5 pb-2">
            <Alert tone="warn" title={props.updates.notice ?? "This copy cannot update itself"} data-testid="settings-update-notice">
              {props.updates.notice ? null : "It was not installed from a package the Vault can replace. New versions are at flowsta.com."}
            </Alert>
          </div>
        )}
      </Card>

      <Card class={LIST} data-testid="settings-leave">
        <SectionLabel class="mx-3.5">Take it off this device</SectionLabel>
        <Rows>
          {many && (
            <Row key="remove">
              <LineIcon q:slot="lead" of="person" />
              <RowTitle>Remove {props.name}</RowTitle>
              <RowNote>Your other {props.identities === 2 ? "identity stays" : "identities stay"}</RowNote>
              <Button q:slot="end" kind="danger" data-testid="settings-remove" onClick$={() => props.onAsk$("remove")}>
                Remove
              </Button>
            </Row>
          )}
          <Row key="erase">
            <LineIcon q:slot="lead" of="erase" />
            <RowTitle>Erase everything</RowTitle>
            <RowNote>{many ? `All ${props.identities} identities on this device` : "Your identity and all its data on this device"}</RowNote>
            <Button q:slot="end" kind="danger" data-testid="settings-erase" onClick$={() => props.onAsk$("erase")}>
              Erase
            </Button>
          </Row>
        </Rows>
      </Card>

      {props.asking && (
        <Dialog title={props.asking === "remove" ? `Remove ${props.name} from this device?` : "Erase everything on this device?"} data-testid="settings-ask">
          <p class="m-0 text-fg-2">
            {props.asking === "remove"
              ? "It goes from this device with all its data, and with what its apps saved here."
              : `${many ? `All ${props.identities} identities go from this device, with all their data` : "Your identity goes from this device, with all its data"}, and with what your apps saved here. This cannot be undone.`}
          </p>
          <Alert tone="warn" title="Have these first">
            Your 24 words bring back who you are. Your private data comes back only from your other devices or an export.
          </Alert>
          <a href="/your-data/" class="v-focus self-start rounded-full text-[15px] font-semibold text-link hover:text-link-hover">
            Go to Export
          </a>
          {props.problem && <Alert tone="bad" title={props.problem} />}
          <StillWorking when={!!props.going.leave} />
          <Button q:slot="actions" size={50} disabled={props.going.leave} data-testid="settings-ask-cancel" onClick$={() => props.onAsk$(null)}>
            Cancel
          </Button>
          <Button q:slot="actions" size={50} kind="danger-filled" busy={props.going.leave} data-testid="settings-ask-yes" onClick$={() => (props.asking === "remove" ? props.onRemove$() : props.onErase$())}>
            {props.asking === "remove" ? "Remove" : "Erase"}
          </Button>
        </Dialog>
      )}
    </>
  );
});
