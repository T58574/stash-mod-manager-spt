<script lang="ts">
  import { X, ChevronLeft, ChevronRight, ExternalLink, ImageOff } from "@lucide/svelte";
  import { openUrl } from "@tauri-apps/plugin-opener";
  import { isSafeHttpUrl, proxyForgeImg } from "../utils/format";

  let {
    images,
    index,
    onClose,
    onChangeIndex,
  }: {
    images: string[];
    index: number;
    onClose: () => void;
    onChangeIndex: (i: number) => void;
  } = $props();

  let broken = $state(false);
  const current = $derived(images[index] ?? "");

  $effect(() => {
    void current;
    broken = false;
  });

  function prev() {
    if (images.length < 2) return;
    onChangeIndex((index - 1 + images.length) % images.length);
  }

  function next() {
    if (images.length < 2) return;
    onChangeIndex((index + 1) % images.length);
  }

  function handleKey(e: KeyboardEvent) {
    if (e.key === "Escape") onClose();
    else if (e.key === "ArrowLeft") prev();
    else if (e.key === "ArrowRight") next();
  }

  async function openExternal() {
    if (isSafeHttpUrl(current)) {
      await openUrl(current).catch(() => {});
    }
  }
</script>

<svelte:window onkeydown={handleKey} />

<div class="lightbox-backdrop" role="dialog" aria-modal="true" onclick={onClose} onkeydown={() => {}} tabindex="-1">
  <!-- svelte-ignore a11y_click_events_have_key_events -->
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="lightbox-inner" onclick={(e) => e.stopPropagation()}>
    <div class="lightbox-bar">
      <span class="tabular counter">{index + 1} / {images.length}</span>
      <div class="bar-actions">
        <button class="btn btn-ghost btn-sm" onclick={openExternal}>
          <ExternalLink size={14} />
        </button>
        <button class="btn btn-secondary btn-icon" onclick={onClose} aria-label="Close">
          <X size={16} />
        </button>
      </div>
    </div>

    <div class="lightbox-stage">
      {#if images.length > 1}
        <button class="nav-arrow nav-left" onclick={prev} aria-label="Previous image">
          <ChevronLeft size={22} />
        </button>
      {/if}

      {#if broken}
        <div class="broken-box">
          <ImageOff size={32} />
          <span>{current}</span>
        </div>
      {:else}
        <img
          src={proxyForgeImg(current)}
          alt=""
          referrerpolicy="no-referrer"
          onerror={() => (broken = true)}
        />
      {/if}

      {#if images.length > 1}
        <button class="nav-arrow nav-right" onclick={next} aria-label="Next image">
          <ChevronRight size={22} />
        </button>
      {/if}
    </div>
  </div>
</div>

<style>
  .lightbox-backdrop {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: rgba(8, 10, 9, 0.88);
    display: flex;
    align-items: center;
    justify-content: center;
    padding: 24px;
    animation: fadeIn 140ms var(--ease-out);
  }

  .lightbox-inner {
    width: 100%;
    height: 100%;
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .lightbox-bar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    color: var(--ink-secondary);
  }

  .counter {
    font-size: 13px;
    font-weight: 500;
  }

  .bar-actions {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .lightbox-stage {
    flex: 1;
    min-height: 0;
    position: relative;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  .lightbox-stage img {
    max-width: calc(100% - 96px);
    max-height: 100%;
    object-fit: contain;
    border-radius: var(--radius-md);
    box-shadow: 0 24px 64px rgba(0, 0, 0, 0.65);
  }

  .nav-arrow {
    position: absolute;
    top: 50%;
    transform: translateY(-50%);
    width: 42px;
    height: 42px;
    border-radius: 50%;
    background: rgba(25, 29, 26, 0.85);
    border: 1px solid var(--border-strong);
    color: var(--ink-primary);
    display: flex;
    align-items: center;
    justify-content: center;
    transition: transform 130ms var(--ease-out), background-color 140ms ease;
  }

  .nav-arrow:hover {
    background: var(--surface-elevated);
  }

  .nav-arrow:active {
    transform: translateY(-50%) scale(0.95);
  }

  .nav-left {
    left: 8px;
  }

  .nav-right {
    right: 8px;
  }

  .broken-box {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 10px;
    color: var(--ink-muted);
    font-size: 12px;
    max-width: 480px;
    text-align: center;
    overflow-wrap: anywhere;
  }

  @keyframes fadeIn {
    from {
      opacity: 0;
    }
  }
</style>
