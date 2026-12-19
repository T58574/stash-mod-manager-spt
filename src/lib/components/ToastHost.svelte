<script lang="ts">
  import { X, CheckCircle2, AlertTriangle, Info } from "@lucide/svelte";

  export interface ToastItem {
    id: number;
    kind: "success" | "error" | "info" | "warn";
    text: string;
  }

  let { toasts, onDismiss }: { toasts: ToastItem[]; onDismiss: (id: number) => void } = $props();
</script>

{#if toasts.length > 0}
  <div class="toast-stack" role="status" aria-live="polite">
    {#each toasts as t (t.id)}
      <div class="toast toast-{t.kind}">
        <span class="toast-icon">
          {#if t.kind === "success"}
            <CheckCircle2 size={16} />
          {:else if t.kind === "error" || t.kind === "warn"}
            <AlertTriangle size={16} />
          {:else}
            <Info size={16} />
          {/if}
        </span>
        <span class="toast-text">{t.text}</span>
        <button class="toast-close" onclick={() => onDismiss(t.id)} aria-label="Dismiss">
          <X size={14} />
        </button>
      </div>
    {/each}
  </div>
{/if}

<style>
  .toast-stack {
    position: fixed;
    right: 20px;
    bottom: 20px;
    z-index: 90;
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-width: 380px;
    pointer-events: none;
  }

  .toast {
    pointer-events: auto;
    display: flex;
    align-items: flex-start;
    gap: 10px;
    padding: 11px 12px;
    background: var(--surface-plate);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-md);
    box-shadow: 0 14px 36px rgba(0, 0, 0, 0.45);
    font-size: 13px;
    color: var(--ink-primary);
    animation: toastIn 220ms var(--ease-out);
  }

  .toast-success {
    border-left: 3px solid var(--status-live);
  }

  .toast-error {
    border-left: 3px solid var(--status-fault);
  }

  .toast-warn {
    border-left: 3px solid var(--status-warn);
  }

  .toast-info {
    border-left: 3px solid var(--accent);
  }

  .toast-icon {
    flex-shrink: 0;
    margin-top: 1px;
    display: flex;
  }

  .toast-success .toast-icon {
    color: var(--status-live);
  }
  .toast-error .toast-icon {
    color: var(--status-fault);
  }
  .toast-warn .toast-icon {
    color: var(--status-warn);
  }
  .toast-info .toast-icon {
    color: var(--accent);
  }

  .toast-text {
    flex: 1;
    line-height: 1.4;
    overflow-wrap: anywhere;
  }

  .toast-close {
    color: var(--ink-muted);
    padding: 2px;
    border-radius: 3px;
    display: flex;
  }

  .toast-close:hover {
    color: var(--ink-primary);
    background: var(--surface-elevated);
  }

  @keyframes toastIn {
    from {
      opacity: 0;
      transform: translateY(10px) scale(0.97);
    }
  }
</style>
