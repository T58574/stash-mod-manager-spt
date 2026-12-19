<script lang="ts">
  import { Copy, Check, FileJson, X, SearchCheck } from "@lucide/svelte";
  import type { InstalledMod } from "../api/backend";
  import type { Dict } from "../i18n/en";
  import type { Lang } from "../i18n";
  import { buildAiPackPrompt } from "../utils/packPrompt";

  let {
    dict,
    lang,
    sptVersion,
    defaultFikaOnly,
    installedMods,
    busy,
    onClose,
    onValidateJson,
    onPickFile,
  }: {
    dict: Dict;
    lang: Lang;
    sptVersion: string | null;
    defaultFikaOnly: boolean;
    installedMods: InstalledMod[];
    busy: boolean;
    onClose: () => void;
    onValidateJson: (raw: string) => Promise<void>;
    onPickFile: () => void;
  } = $props();

  let wishes = $state("");
  let fikaOnly = $state(false);
  let rawJson = $state("");
  let copied = $state(false);

  $effect(() => {
    fikaOnly = defaultFikaOnly;
  });

  const promptText = $derived(
    buildAiPackPrompt({
      sptVersion,
      fikaOnly,
      wishes,
      installedMods,
      lang,
    })
  );

  async function copyPrompt() {
    try {
      await navigator.clipboard.writeText(promptText);
      copied = true;
      window.setTimeout(() => (copied = false), 2000);
    } catch {
      // clipboard blocked or unavailable
    }
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events -->
<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="modal-backdrop" onclick={() => !busy && onClose()}>
  <div
    class="modal-panel pack-modal"
    role="dialog"
    aria-modal="true"
    tabindex="-1"
    onclick={(e) => e.stopPropagation()}
  >
    <div class="pack-head">
      <h2>{dict.library.aiPackTitle}</h2>
      <button class="btn btn-ghost btn-icon" disabled={busy} onclick={onClose} aria-label="Close">
        <X size={16} />
      </button>
    </div>

    <div class="pack-body">
      <section class="pack-step">
        <div class="step-head">
          <span class="step-num tabular">1</span>
          <strong>{dict.library.aiPackStep1}</strong>
        </div>
        <div class="step-controls">
          <input
            class="field wish-input"
            type="text"
            bind:value={wishes}
            placeholder={dict.library.aiPackWishesPlaceholder}
          />
          <label class="fika-check">
            <input type="checkbox" bind:checked={fikaOnly} />
            <span>{dict.discover.fikaOnly}</span>
          </label>
          <button class="btn btn-secondary btn-sm" type="button" onclick={copyPrompt}>
            {#if copied}
              <Check size={14} />
              <span>{dict.library.aiPackCopied}</span>
            {:else}
              <Copy size={14} />
              <span>{dict.library.aiPackCopyPrompt}</span>
            {/if}
          </button>
        </div>
        <textarea class="field prompt-preview" readonly rows="6" value={promptText}></textarea>
      </section>

      <section class="pack-step">
        <div class="step-head">
          <span class="step-num tabular">2</span>
          <strong>{dict.library.aiPackStep2}</strong>
          <button class="btn btn-ghost btn-sm file-btn" type="button" disabled={busy} onclick={onPickFile}>
            <FileJson size={14} />
            <span>{dict.library.importList}</span>
          </button>
        </div>
        <textarea
          class="field json-input"
          rows="7"
          bind:value={rawJson}
          placeholder={dict.library.aiPackJsonPlaceholder}
        ></textarea>
      </section>
    </div>

    <div class="pack-foot">
      <button class="btn btn-secondary" disabled={busy} onclick={onClose}>
        {dict.library.cancel}
      </button>
      <button
        class="btn btn-primary"
        disabled={busy || !rawJson.trim()}
        onclick={() => onValidateJson(rawJson)}
      >
        <SearchCheck size={15} />
        <span>{busy ? dict.library.aiPackValidating : dict.library.aiPackValidate}</span>
      </button>
    </div>
  </div>
</div>

<style>
  .pack-modal {
    width: min(720px, 94vw);
    max-height: 88vh;
    display: flex;
    flex-direction: column;
    overflow: hidden;
  }

  .pack-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 16px 20px;
    border-bottom: 1px solid var(--border-subtle);
  }

  .pack-head h2 {
    margin: 0;
    font-size: 16px;
  }

  .pack-body {
    padding: 18px 20px;
    overflow-y: auto;
    display: flex;
    flex-direction: column;
    gap: 18px;
  }

  .pack-step {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .step-head {
    display: flex;
    align-items: center;
    gap: 10px;
    font-size: 13px;
  }

  .step-num {
    width: 22px;
    height: 22px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    display: inline-flex;
    align-items: center;
    justify-content: center;
    font-size: 12px;
    font-weight: 600;
  }

  .file-btn {
    margin-left: auto;
  }

  .step-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px;
  }

  .wish-input {
    flex: 1;
    min-width: 220px;
  }

  .fika-check {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    font-size: 12px;
    color: var(--ink-muted);
    cursor: pointer;
    user-select: none;
  }

  .prompt-preview,
  .json-input {
    width: 100%;
    font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
    font-size: 12px;
    line-height: 1.45;
    resize: vertical;
  }

  .prompt-preview {
    color: var(--ink-muted);
  }

  .pack-foot {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 14px 20px;
    border-top: 1px solid var(--border-subtle);
  }
</style>
