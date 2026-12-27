import { component$, useSignal, $, type QRL, type Signal } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { Alert } from "~/components/ui/Alert";
import { Button } from "~/components/ui/Button";
import { Dialog } from "~/components/ui/Dialog";
import ImageCropper from "~/components/sign-it/ImageCropper";

/**
 * Edit-thumbnail modal. Shared between the dashboard recent-signatures
 * list (sign-it/index.tsx) and the all-signatures page
 * so adding new per-signature actions
 * (Amend, etc.) keeps the two surfaces in sync.
 *
 * Parent owns the `target` signal (which signature is being edited /
 * null when closed). Internal state - picked image, cropped canvas,
 * saving flag, error message - lives in the modal because it's
 * modal-scoped.
 *
 * On success, calls onSaved$(action_hash, thumbnail) so the parent can
 * update its local signature list without a full refetch.
 *
 * Mirrors Website/src/components/sign-it/EditThumbnailModal.tsx (uses
 * the local conductor via Tauri invoke instead of the API).
 */

interface Props {
  target: Signal<any | null>;
  onSaved$: QRL<(actionHash: string, thumbnail: string) => void>;
}

export default component$<Props>(({ target, onSaved$ }) => {
  const image = useSignal<string | null>(null);
  const canvas = useSignal<HTMLCanvasElement | null>(null);
  const saving = useSignal(false);
  // Holds the in-flight publish so closing the modal doesn't cancel it.
  const backgroundSave = useSignal<any>(null);
  const error = useSignal("");

  const reset = $(() => {
    target.value = null;
    image.value = null;
    canvas.value = null;
    error.value = "";
  });

  // A real <input type=file> behind a <label>: the picker opens natively on
  // the first click. (A programmatic input.click() fires only after the
  // lazy-loaded handler arrives - outside the click's user-gesture window -
  // so the webview swallowed the first attempt.)
  const handleFileChosen = $((_: Event, el: HTMLInputElement) => {
    const file = el.files?.[0];
    if (!file) return;
    const reader = new FileReader();
    reader.onload = (e) => {
      image.value = e.target?.result as string;
    };
    reader.readAsDataURL(file);
    el.value = "";
  });

  const handleSave = $(async () => {
    if (!target.value?.action_hash) return;
    if (!canvas.value) {
      error.value = "Pick an image first.";
      return;
    }
    saving.value = true;
    error.value = "";
    try {
      const thumbnail = canvas.value.toDataURL("image/jpeg", 0.7);
      if (thumbnail.length > 15000) {
        error.value = "That picture is too large. Try a simpler one.";
        saving.value = false;
        return;
      }
      const actionHash = target.value.action_hash;
      // The save publishes to the signing network - on a fresh vault the
      // network walk can take a minute or two. If the user closes the
      // modal meanwhile, the publish keeps going and the list updates
      // when it lands.
      const pending = invoke("set_thumbnail", {
        actionHashHex: actionHash,
        thumbnail,
      }).then(
        async () => {
          await onSaved$(actionHash, thumbnail);
          return null;
        },
        (e: any) => (typeof e === "string" ? e : e?.message) || "The picture could not be saved. Try again.",
      );
      backgroundSave.value = pending as any;
      const failure = await pending;
      if (failure) {
        error.value = failure;
      } else if (target.value?.action_hash === actionHash) {
        target.value = null;
        image.value = null;
        canvas.value = null;
      }
    } catch (e: any) {
      console.error("Thumbnail save error:", e);
      error.value = (typeof e === "string" ? e : e.message) || "The picture could not be saved. Try again.";
    } finally {
      saving.value = false;
    }
  });

  // Closing while a save is in flight leaves the publish running.
  const closeKeepPublishing = $(() => {
    target.value = null;
    image.value = null;
    canvas.value = null;
  });
  const chooseAnother = $(() => {
    image.value = null;
    canvas.value = null;
  });
  const onCropped = $((c: HTMLCanvasElement) => {
    canvas.value = c;
  });

  if (!target.value) return null;
  return (
    <Dialog title="Change the picture" from="It is what people see beside the name." wide data-testid="creation-picture-dialog">

        {!image.value ? (
          <label
            for="thumbnail-file-input"
            class="flex cursor-pointer flex-col items-center justify-center rounded-[18px] border-2 border-dashed border-control-line bg-inset p-10 transition-colors hover:border-accent"
          >
            <input
              id="thumbnail-file-input"
              type="file"
              accept="image/*"
              class="hidden"
              onChange$={handleFileChosen}
            />
            <svg class="mb-3 h-10 w-10 text-fg-2" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={1.5}>
              <path stroke-linecap="round" stroke-linejoin="round" d="M2.25 15.75l5.159-5.159a2.25 2.25 0 013.182 0l5.159 5.159m-1.5-1.5l1.409-1.409a2.25 2.25 0 013.182 0l2.909 2.909M3.75 21h16.5A2.25 2.25 0 0022.5 18.75V5.25A2.25 2.25 0 0020.25 3H3.75A2.25 2.25 0 001.5 5.25v13.5A2.25 2.25 0 003.75 21z" />
            </svg>
            <p class="text-[15px] font-medium text-fg">Choose a picture</p>
          </label>
        ) : (
          <div>
            <ImageCropper
              imageSrc={image.value}
              cropShape="square"
              outputSize={128}
              onCropComplete$={onCropped}
            />
            <button
              type="button"
              class="v-focus mt-2 min-h-11 text-[15px] font-semibold text-link underline underline-offset-4 transition-colors hover:text-link-hover"
              onClick$={chooseAnother}
            >
              Choose another picture
            </button>
          </div>
        )}

        {error.value && (
          <Alert tone="bad" title="That did not work">
            {error.value}
          </Alert>
        )}

        {saving.value && (
          <p class="text-[15px] leading-relaxed text-fg-2">
            Saving it to the network. On a new Vault this can take a minute
            or two. You can close this; the picture shows once it is saved.
          </p>
        )}

      <Button q:slot="actions" size={50} onClick$={saving.value ? closeKeepPublishing : reset} data-testid="creation-picture-cancel">
        {saving.value ? "Close and keep saving" : "Cancel"}
      </Button>
      {image.value && (
        <Button q:slot="actions" kind="primary" size={50} disabled={saving.value || !canvas.value} onClick$={handleSave} data-testid="creation-picture-save">
          {saving.value ? "Saving" : "Save"}
        </Button>
      )}
    </Dialog>
  );
});
