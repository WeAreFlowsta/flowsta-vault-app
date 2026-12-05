import { component$ } from "@builder.io/qwik";
import { checkVaultPassword } from "~/lib/password-strength";

interface Props {
  password: string;
}

/** Live strength meter + hint under a vault-password field. Renders nothing
 *  for an empty field. Uses the shared `checkVaultPassword` policy. */
export const PasswordStrength = component$<Props>(({ password }) => {
  if (!password) return null;
  const check = checkVaultPassword(password);

  const barColor = !check.valid
    ? "bg-bad"
    : check.strength >= 3
      ? "bg-ok"
      : check.strength === 2
        ? "bg-warn"
        : "bg-warn";
  const textColor = !check.valid
    ? "text-bad"
    : check.strength >= 3
      ? "text-ok"
      : "text-warn";
  // Filled segments: invalid = 1 (red), fair/good/strong = 1/2/3 of 3.
  const filled = check.valid ? check.strength : 1;

  return (
    <div class="mb-3">
      <div class="mb-1 flex gap-1">
        {[1, 2, 3].map((seg) => (
          <div
            key={seg}
            class={{
              "h-1.5 flex-1 rounded-full": true,
              [barColor]: seg <= filled,
              "bg-track": seg > filled,
            }}
          />
        ))}
      </div>
      {check.label && (
        <p class={["text-xs", textColor]}>
          {check.label}
          {check.hint ? <span class="text-fg-2"> - {check.hint}</span> : null}
        </p>
      )}
    </div>
  );
});
