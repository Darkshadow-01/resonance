/**
 * Command palette + queue dialog host state.
 *
 * The palette is mounted once per route page (`<CommandPalette />` at the top
 * of every authenticated route — the root layout is owned by another agent, so
 * the host is per-page rather than global). A tiny registry keeps behaviour
 * correct when SvelteKit transiently has two hosts mounted during a client
 * navigation, or none at all (login, playlist detail until its owner mounts
 * the host): only the primary host renders, and a toggle with no host is a
 * no-op rather than a stuck "open" flag.
 */
export class CommandPaletteStore {
  /** Palette dialog visibility (reactive). */
  isOpen = $state(false);
  /** Shortcut-help overlay (`?`) visibility (reactive). */
  isHelpOpen = $state(false);

  /** Registered host ids in registration order; the first is the renderer. */
  private hosts: number[] = [];
  /** Reactive head of `hosts` — only this host renders the dialogs. */
  primaryHostId: number | null = $state(null);

  /** Element focused when the palette opened — restored on close. */
  private trigger: HTMLElement | null = null;
  /** Element focused when the help overlay opened — restored on close. */
  private helpTrigger: HTMLElement | null = null;

  /** Monotonic host-id source — one id per mounted `<CommandPalette />`. */
  private seq = 0;
  allocateHostId(): number {
    return ++this.seq;
  }

  registerHost(id: number): () => void {
    if (!this.hosts.includes(id)) this.hosts.push(id);
    this.primaryHostId = this.hosts[0] ?? null;
    return () => this.unregisterHost(id);
  }

  private unregisterHost(id: number): void {
    this.hosts = this.hosts.filter((h) => h !== id);
    this.primaryHostId = this.hosts[0] ?? null;
    // The host that owned an open dialog is gone (navigation/teardown):
    // close instead of leaving a flag nothing renders.
    if (this.isOpen) this.close();
    if (this.isHelpOpen) this.closeHelp();
  }

  /** True when at least one `<CommandPalette />` is mounted. */
  get canOpen(): boolean {
    return this.hosts.length > 0;
  }

  open(): void {
    if (!this.canOpen || this.isOpen) return;
    const active = document.activeElement;
    this.trigger = active instanceof HTMLElement ? active : null;
    this.isHelpOpen = false; // one modal surface at a time
    this.isOpen = true;
  }

  close(): void {
    if (!this.isOpen) return;
    this.isOpen = false;
    const trigger = this.trigger;
    this.trigger = null;
    // Restore focus to whatever opened the palette — but only if it is still
    // in the document (a navigating page may have unmounted it).
    if (trigger && trigger.isConnected) trigger.focus();
  }

  /** Ctrl/Cmd+K entry point (wired through keyboardShortcuts.ts). */
  toggle(): void {
    if (this.isOpen) this.close();
    else this.open();
  }

  /** `?` overlay open (wired through keyboardShortcuts.ts). */
  openHelp(): void {
    if (!this.canOpen || this.isHelpOpen) return;
    const active = document.activeElement;
    this.helpTrigger = active instanceof HTMLElement ? active : null;
    this.isOpen = false; // one modal surface at a time
    this.isHelpOpen = true;
  }

  closeHelp(): void {
    if (!this.isHelpOpen) return;
    this.isHelpOpen = false;
    const trigger = this.helpTrigger;
    this.helpTrigger = null;
    if (trigger && trigger.isConnected) trigger.focus();
  }

  /** `?` entry point — toggle so a second press dismisses. */
  toggleHelp(): void {
    if (this.isHelpOpen) this.closeHelp();
    else this.openHelp();
  }
}

export const commandPalette = new CommandPaletteStore();
