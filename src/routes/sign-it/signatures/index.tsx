import { component$, useContext, useSignal, useVisibleTask$, $ } from "@builder.io/qwik";
import { invoke } from "@tauri-apps/api/core";
import { AgreementSignatureRow } from "~/components/sign-it/AgreementSignatureRow";
import type { AgreementSignature } from "~/lib/agreements";
import { Link } from "@builder.io/qwik-city";
import { GlassButton } from "~/components/common/GlassButton";
import { LoadingSignatures } from "~/components/sign-it/LoadingSignatures";
import EditThumbnailModal from "~/components/sign-it/EditThumbnailModal";
import RevokeSignatureModal from "~/components/sign-it/RevokeSignatureModal";
import AmendSignatureModal from "~/components/sign-it/AmendSignatureModal";
import EditHistoryExpander from "~/components/sign-it/EditHistoryExpander";
import { formatLicense, formatAiGeneration } from "~/lib/sign-it-labels";
import { signaturesContext } from "~/lib/context";
import { persistSignaturesCache } from "~/lib/signatures-cache";
import { PillButton } from "~/components/ui/PillButton";
import { Tabs } from "~/components/ui/Tabs";
import { KIND_LABEL, kindsIn, pick, rowsFrom, type SignatureKind } from "~/lib/signature-rows";

/** The search field shows once the list is longer than a glance. */
const SEARCH_FROM = 7;

function getDefaultThumbnail(sig: any): string {
  const hashType = sig.perceptual_hash?.hash_type;
  if (hashType === "ImagePHash") return "/sign-it/thumbnails/image.svg";
  if (hashType === "AudioChromaprint") return "/sign-it/thumbnails/audio.svg";
  if (hashType === "VideoPHash") return "/sign-it/thumbnails/video.svg";
  const name = (sig.fileName || "").toLowerCase();
  if (/\.(png|jpe?g|gif|bmp|tiff?|webp|svg)$/i.test(name)) return "/sign-it/thumbnails/image.svg";
  if (/\.(mp3|wav|flac|ogg|aac|m4a)$/i.test(name)) return "/sign-it/thumbnails/audio.svg";
  if (/\.(mp4|mkv|avi|webm|mov)$/i.test(name)) return "/sign-it/thumbnails/video.svg";
  if (/\.(pdf|doc|docx|odt|rtf|txt)$/i.test(name)) return "/sign-it/thumbnails/document.svg";
  if (/\.(js|ts|py|rs|go|java|c|cpp|css|html|json|xml|yaml|sh)$/i.test(name)) return "/sign-it/thumbnails/code.svg";
  if (/\.(zip|tar|gz|bz2|7z|rar)$/i.test(name)) return "/sign-it/thumbnails/archive.svg";
  return "/sign-it/thumbnails/file.svg";
}

/** Human label for `perceptual_hash.hash_type`. Falls back to "File" so
 * the badge slot stays consistent for documents/code/archives. */
function fileTypeLabel(hashType: string | null | undefined): string {
  switch (hashType) {
    case "ImagePHash":
      return "Image";
    case "AudioChromaprint":
      return "Audio";
    case "VideoPHash":
      return "Video";
    default:
      return "File";
  }
}

function formatRelativeTime(timestampMs: number): string {
  const now = Date.now();
  const diff = now - timestampMs;
  const minutes = Math.floor(diff / 60000);
  if (minutes < 1) return "Just now";
  if (minutes < 60) return `${minutes}m ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  if (days < 7) return `${days}d ago`;
  return new Date(timestampMs).toLocaleDateString();
}

export default component$(() => {
  // Shared signatures store from layout - same fetch backs Overview, Sign It,
  // and this page so navigation between them is instant and re-using sigs
  // doesn't trigger another fetch.
  const sigStore = useContext(signaturesContext);
  const signatures = sigStore.signatures;
  const loaded = sigStore.loaded;
  const showRevoked = useSignal(false);
  const search = useSignal("");
  const kind = useSignal<SignatureKind | null>(null);
  // What the person signed on agreements, kept by the Vault itself and read
  // here: each agreement is one row beside the files.
  const onAgreements = useSignal<AgreementSignature[]>([]);
  // eslint-disable-next-line qwik/no-use-visible-task
  useVisibleTask$(async () => {
    onAgreements.value = await invoke<AgreementSignature[]>("agreement_signatures").catch(() => []);
  });
  const pickKind = $((index: number) => {
    const kinds = kindsIn(rowsFrom([...signatures.value, ...onAgreements.value] as any));
    kind.value = index === 0 ? null : kinds[index - 1] ?? null;
  });

  // Modal targets. Internal state (form values, in-flight flags, errors)
  // lives inside each shared modal component below.
  const revokeTarget = useSignal<any | null>(null);
  const amendTarget = useSignal<any | null>(null);
  const editThumbTarget = useSignal<any | null>(null);

  const onRevoked = $((actionHash: string) => {
    signatures.value = signatures.value.filter((s) => s.action_hash !== actionHash);
    persistSignaturesCache(signatures.value);
  });

  const onAmended = $(async () => {
    await sigStore.refresh();
  });

  const onThumbnailSaved = $((actionHash: string, thumbnail: string) => {
    signatures.value = signatures.value.map((s) =>
      s.action_hash === actionHash ? { ...s, thumbnail } : s
    );
    persistSignaturesCache(signatures.value);
  });

  // No fetch task here - the layout's signaturesContext already owns the
  // fetch. We just consume the shared signal.

  return (
    <div>
      <div class="mb-6 flex items-center gap-3">
        <Link
          href="/sign-it/"
          class="v-focus flex h-9 w-9 items-center justify-center rounded-full border border-control-line text-fg-2 transition-colors hover:border-accent hover:text-fg"
        >
          <svg class="h-4 w-4" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={2}>
            <path stroke-linecap="round" stroke-linejoin="round" d="M15.75 19.5L8.25 12l7.5-7.5" />
          </svg>
        </Link>
        <h1 class="text-2xl font-extrabold text-fg">All Signatures</h1>
      </div>

      <div>
        {!loaded.value ? (
          <div class="v-surface-shadow flex items-center justify-center rounded-3xl border border-surface-line bg-surface p-6">
            <LoadingSignatures />
          </div>
        ) : signatures.value.length + onAgreements.value.length === 0 ? (
          <div class="v-surface-shadow rounded-3xl border border-surface-line bg-surface p-8 text-center">
            <svg class="mx-auto mb-3 h-10 w-10 text-label" fill="none" viewBox="0 0 24 24" stroke="currentColor" stroke-width={1.5}>
              <path stroke-linecap="round" stroke-linejoin="round" d="M16.862 4.487l1.687-1.688a1.875 1.875 0 112.652 2.652L10.582 16.07a4.5 4.5 0 01-1.897 1.13L6 18l.8-2.685a4.5 4.5 0 011.13-1.897l8.932-8.931z" />
            </svg>
            <p class="mb-1 text-sm font-bold text-fg">No signatures yet</p>
            <p class="mb-4 text-[13px] text-fg-2">
              Sign a file to get started.
            </p>
            <Link href="/sign-it/" class="inline-block">
              <GlassButton>Sign a File</GlassButton>
            </Link>
          </div>
        ) : (() => {
          // One row per thing signed: a file with its amendments, an
          // agreement or a team with every signature made on it.
          const rows = rowsFrom([...signatures.value, ...onAgreements.value] as any);
          const standing = rows.filter((row) => !row.revoked);
          const kinds = kindsIn(standing);
          const picked = pick(standing, { kind: kind.value, query: search.value });
          const active = picked.filter((row) => row.kind !== "agreement").map((row) => row.current as any);
          const agreements = picked.filter((row) => row.kind === "agreement");
          const revoked = rows.filter((row) => row.revoked).map((row) => row.current as any);
          return (
            <div>
              {(kinds.length > 1 || standing.length >= SEARCH_FROM) && (
                <div class="mb-4 flex flex-wrap items-center gap-3">
                  {kinds.length > 1 && (
                    <Tabs
                      items={["All", ...kinds.map((k) => KIND_LABEL[k])]}
                      active={kind.value ? kinds.indexOf(kind.value) + 1 : 0}
                      onPick$={pickKind}
                    />
                  )}
                  {standing.length >= SEARCH_FROM && (
                    <input
                      type="search"
                      aria-label="Search signatures"
                      placeholder="Search"
                      data-testid="signatures-search"
                      value={search.value}
                      onInput$={(_, el) => { search.value = el.value; }}
                      class="v-focus ml-auto min-h-11 w-full rounded-full border border-control-line bg-field px-4 text-sm text-fg placeholder:text-label sm:w-64"
                    />
                  )}
                </div>
              )}
              {picked.length === 0 && standing.length > 0 && (
                <p class="py-6 text-center text-sm text-fg-2" data-testid="signatures-none-found">Nothing found.</p>
              )}
              {/* Agreements: one row each, however many records were signed */}
              {agreements.length > 0 && (
                <div class="mb-3 space-y-3">
                  {agreements.map((row) => (
                    <AgreementSignatureRow
                      key={row.key}
                      records={[row.current, ...row.earlier] as any}
                    />
                  ))}
                </div>
              )}
              {/* Active signatures */}
              <div class="space-y-3">
                {active.map((sig: any, i: number) => (
                  <div key={sig.action_hash || i} data-testid="signature-row" data-file-hash={sig.file_hash} class="v-surface-shadow rounded-3xl border border-surface-line bg-surface px-[22px] py-4">
                    <div class="flex items-center gap-3 mb-3 min-w-0">
                      <img
                        src={sig.thumbnail || getDefaultThumbnail(sig)}
                        alt=""
                        width={48}
                        height={48}
                        class="h-12 w-12 shrink-0 rounded-lg object-cover"
                      />
                      {sig.fileName || sig.title ? (
                        <span class="min-w-0 flex-1 truncate text-base font-bold text-fg">
                          {sig.fileName || sig.title}
                        </span>
                      ) : (
                        <span class="min-w-0 flex-1 truncate font-mono text-sm text-fg-2">
                          {sig.file_hash?.slice(0, 16)}...
                        </span>
                      )}
                      <span class="ml-2 shrink-0 rounded-full border border-ok-line bg-ok-soft px-2 py-0.5 text-xs text-ok">Active</span>
                    </div>
                    <div class="flex flex-wrap items-center gap-2 text-xs text-fg-2">
                      <span class="rounded-full border border-inset-line bg-inset px-2 py-0.5 text-fg">
                        {fileTypeLabel(sig.perceptual_hash?.hash_type)}
                      </span>
                      {sig.intent && (
                        <span class="rounded-full border border-inset-line bg-inset px-2 py-0.5">{sig.intent}</span>
                      )}
                      {sig.ai_generation && sig.ai_generation !== "None" && (
                        <span class="rounded-full border border-warn-line bg-warn-soft px-2 py-0.5 text-warn">
                          {formatAiGeneration(sig.ai_generation)}
                        </span>
                      )}
                      {sig.content_rights?.license && (
                        <span class="rounded-full border border-info-line bg-info-soft px-2 py-0.5 text-info">
                          {formatLicense(sig.content_rights.license)}
                        </span>
                      )}
                      {sig.expires_at && (sig.expires_at > Date.now() ? (
                        <span class="rounded-full border border-inset-line bg-inset px-2 py-0.5 text-fg">
                          Expires {new Date(sig.expires_at).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" })}
                        </span>
                      ) : (
                        <span class="rounded-full border border-warn-line bg-warn-soft px-2 py-0.5 text-warn">
                          Expired {new Date(sig.expires_at).toLocaleDateString("en-GB", { day: "numeric", month: "short", year: "numeric" })}
                        </span>
                      ))}
                      {sig.tags?.map((tag: string) => (
                        <span key={tag} class="rounded-full border border-inset-line bg-inset px-2 py-0.5 text-fg-2">
                          #{tag}
                        </span>
                      ))}
                      {sig.signed_at && (
                        <span class="px-1">{formatRelativeTime(sig.signed_at)}</span>
                      )}
                      {sig.action_hash && (
                        <div class="ml-auto flex flex-wrap gap-2">
                          {/^flowsta_signing_v1_(3|4|5)(@|$)/.test(String(sig.signing_app_id ?? "")) && (
                            <PillButton accent="amber"
                              onClick$={() => { editThumbTarget.value = sig; }}
                            >
                              Edit thumbnail
                            </PillButton>
                          )}
                          <PillButton accent="sky"
                            onClick$={() => { amendTarget.value = sig; }}
                          >
                            Amend
                          </PillButton>
                          <PillButton accent="red"
                            onClick$={() => { revokeTarget.value = sig; }}
                          >
                            Revoke
                          </PillButton>
                        </div>
                      )}
                    </div>
                    {sig.comment && (
                      <p class="mt-2 text-xs italic text-fg-2 line-clamp-2" title={sig.comment}>
                        {sig.comment}
                      </p>
                    )}
                    <EditHistoryExpander current={sig as any} allSigs={signatures.value as any} />
                  </div>
                ))}
              </div>

              {/* Revoked signatures toggle */}
              {revoked.length > 0 && (
                <div class="mt-4">
                  <button
                    type="button"
                    class="v-focus text-[13px] font-bold text-link transition-colors hover:text-link-hover"
                    onClick$={() => { showRevoked.value = !showRevoked.value; }}
                  >
                    {showRevoked.value ? "Hide" : "Show"} revoked ({revoked.length})
                  </button>
                  {showRevoked.value && (
                    <div class="mt-3 space-y-3">
                      {revoked.map((sig: any, i: number) => (
                        <div key={i} class="rounded-3xl border border-bad-line bg-surface px-[22px] py-4 opacity-60">
                          <div class="flex items-center justify-between mb-2">
                            <span class="truncate font-mono text-sm text-fg-2 line-through">
                              {sig.file_hash?.slice(0, 16)}...
                            </span>
                            <span class="ml-3 shrink-0 rounded-full border border-bad-line bg-bad-soft px-2 py-0.5 text-xs text-bad">Revoked</span>
                          </div>
                          <div class="flex flex-wrap gap-3 text-xs text-fg-2">
                            {sig.revocation_reason && (
                              <span>{sig.revocation_reason}</span>
                            )}
                            {sig.revoked_at && (
                              <span>Revoked {formatRelativeTime(sig.revoked_at)}</span>
                            )}
                            {sig.signed_at && (
                              <span>Signed {formatRelativeTime(sig.signed_at)}</span>
                            )}
                          </div>
                        </div>
                      ))}
                    </div>
                  )}
                </div>
              )}
            </div>
          );
        })()}
      </div>

      <EditThumbnailModal target={editThumbTarget} onSaved$={onThumbnailSaved} />

      <RevokeSignatureModal target={revokeTarget} onRevoked$={onRevoked} />
      <AmendSignatureModal target={amendTarget} onAmended$={onAmended} />
    </div>
  );
});
