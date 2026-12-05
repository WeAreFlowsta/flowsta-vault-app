import { component$, Slot } from "@builder.io/qwik";

interface StatCardProps {
  label: string;
  value: string;
  subtitle?: string;
}

export const StatCard = component$<StatCardProps>((props) => {
  return (
    <div class="v-surface-shadow rounded-3xl border border-surface-line bg-surface px-[22px] py-5">
      <div class="mb-2 flex items-center gap-2 text-fg-2">
        <Slot name="icon" />
        <span class="text-sm font-medium">{props.label}</span>
      </div>
      <div class="text-3xl font-extrabold text-fg">{props.value}</div>
      {props.subtitle && (
        <div class="mt-1 text-sm text-fg-2">{props.subtitle}</div>
      )}
    </div>
  );
});
