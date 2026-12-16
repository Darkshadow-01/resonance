<script lang="ts">
  /**
   * One inline error line, one voice.
   *
   * This markup — a `text-sm` line over the error token with `role="alert"` —
   * was written out five times in the settings route before this existed. The
   * duplication was the lesser problem: the *announcement* was a thing each
   * site had to remember, so a new inline error could be an unannounced `<p>`
   * by accident. Owning it here makes `role="alert"` part of the component
   * rather than a detail of the call site.
   *
   * `role="alert"` is implicitly `aria-live="assertive"`: the message is read
   * when it appears, without moving focus — what an error that arrives *after*
   * an action needs. `class` carries placement (margins) only; colour, size and
   * the role are the component's, not the caller's.
   */
  let { message, class: className = '' }: { message: string; class?: string } = $props();
</script>

<p class="text-sm {className}" style="color: var(--error-light);" role="alert">{message}</p>
