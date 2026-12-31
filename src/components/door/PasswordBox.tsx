/** A password that is typed once: the eye shows it, so nobody types it twice. */
import { component$, useConstant, useId, useSignal, type QRL } from "@builder.io/qwik";
import { strengthOf } from "~/lib/setup";

interface PasswordBoxProps {
  label: string;
  value: string;
  /** A new password: how good it is stands under it. */
  fresh?: boolean;
  help?: string;
  disabled?: boolean;
  /** What is wrong with it is said at the foot of the step. */
  wrong?: boolean;
  onInput$: QRL<(value: string) => void>;
  "data-testid"?: string;
}

/** How good a new password is, in three bars and a few words. */
export const Strength = component$<{ password: string }>(({ password }) => {
  const strength = strengthOf(password);
  return (
    <span class="flex items-center gap-3 text-[14.5px] text-fg-2" data-testid="password-strength">
      <span aria-hidden="true" class="v-door-bars !w-[110px]">
        {[1, 2, 3].map((bar) => (
          <i key={bar} data-on={bar <= strength.bars || undefined} data-good={strength.bars > 1 || undefined} />
        ))}
      </span>
      {strength.says}
    </span>
  );
});

export const PasswordBox = component$<PasswordBoxProps>(({ label, value, fresh = false, help, disabled = false, wrong = false, onInput$, ...rest }) => {
  const shown = useSignal(false);
  const box = useSignal<HTMLInputElement>();
  // Written once: a later render must not put back what stood before the last key.
  const first = useConstant(() => value);
  const id = useId();
  return (
    <div class="flex flex-col gap-[7px] text-left">
      <label class="flex flex-col gap-[7px]">
        <span class="text-[15px] font-semibold text-fg">{label}</span>
        <span class="relative block">
          <input
            ref={box}
            type={shown.value ? "text" : "password"}
            value={first}
            autocomplete={fresh ? "new-password" : "current-password"}
            disabled={disabled}
            aria-invalid={wrong || undefined}
            aria-describedby={`${wrong ? "setup-problem " : ""}${id}`}
            data-testid={rest["data-testid"]}
            onInput$={(_, el) => onInput$(el.value)}
            class="v-focus min-h-[54px] w-full rounded-full border border-control-line bg-field py-0 pl-5 pr-[58px] text-base text-fg disabled:opacity-45"
          />
        </span>
      </label>
      {/* Beside the label, not in it: a press on it must not be a press on the field. */}
      <div class="relative h-0">
        <button
          type="button"
          class="v-door-eye !absolute bottom-[12px] right-[5px]"
          aria-label={shown.value ? "Hide the password" : "Show the password"}
          aria-pressed={shown.value}
          onClick$={() => {
            shown.value = !shown.value;
            box.value?.focus();
          }}
        >
          <svg aria-hidden="true" width="21" height="21" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">
            <path d="M2.500 12s3.500-6.500 9.500-6.500 9.500 6.500 9.500 6.500-3.500 6.500-9.500 6.500S2.500 12 2.500 12zM12 9a3 3 0 1 0 0 6 3 3 0 0 0 0-6z" />
            {shown.value && <path d="M4 4l16 16" />}
          </svg>
        </button>
      </div>
      <div id={id} class="flex flex-col gap-[7px] empty:hidden">
      {fresh && <Strength password={value} />}
      {help && <small class="text-[14.5px] text-fg-2">{help}</small>}
      </div>
    </div>
  );
});
