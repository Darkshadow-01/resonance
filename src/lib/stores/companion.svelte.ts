import { read, write } from '../services/storage';

const KEY_OPEN = 'resonance.companion_open';
const KEY_TAB = 'resonance.companion_tab';

export type CompanionTab = 'queue' | 'lyrics';

function readInitialOpen(): boolean {
  return read(KEY_OPEN, (raw) => raw === 'true', false);
}

function readInitialTab(): CompanionTab {
  return read(KEY_TAB, (raw) => (raw === 'lyrics' ? 'lyrics' : 'queue'), 'queue');
}

export class CompanionStore {
  isOpen = $state(readInitialOpen());
  activeTab = $state<CompanionTab>(readInitialTab());

  private persist(): void {
    write(KEY_OPEN, String(this.isOpen));
    write(KEY_TAB, this.activeTab);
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
