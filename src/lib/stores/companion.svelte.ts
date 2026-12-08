const KEY_OPEN = 'resonance.companion_open';
const KEY_TAB = 'resonance.companion_tab';

export type CompanionTab = 'queue' | 'lyrics';

function readInitialOpen(): boolean {
  if (typeof localStorage === 'undefined') return false;
  return localStorage.getItem(KEY_OPEN) === 'true';
}

function readInitialTab(): CompanionTab {
  if (typeof localStorage === 'undefined') return 'queue';
  return localStorage.getItem(KEY_TAB) === 'lyrics' ? 'lyrics' : 'queue';
}

export class CompanionStore {
  isOpen = $state(readInitialOpen());
  activeTab = $state<CompanionTab>(readInitialTab());

  private persist(): void {
    if (typeof localStorage === 'undefined') return;
    localStorage.setItem(KEY_OPEN, String(this.isOpen));
    localStorage.setItem(KEY_TAB, this.activeTab);
  }

  toggle(): void {
    this.isOpen = !this.isOpen;
    this.persist();
  }

  open(tab?: CompanionTab): void {
    this.isOpen = true;
    if (tab) this.activeTab = tab;
    this.persist();
  }

  close(): void {
    this.isOpen = false;
    this.persist();
  }

  setTab(tab: CompanionTab): void {
    this.activeTab = tab;
    this.persist();
  }
}

export const companion = new CompanionStore();
