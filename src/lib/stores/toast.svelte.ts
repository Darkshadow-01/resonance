export interface Toast {
  id: string;
  type: 'success' | 'error' | 'info' | 'warning';
  title: string;
  message: string;
  createdAt: number;
  timeout: number;
}

export class ToastStore {
  toasts: Toast[] = $state([]);
  private counter = 0;

  showToast({
    type,
    title,
    message,
    timeout = 5000,
  }: Omit<Toast, 'id' | 'createdAt' | 'timeout'> & { timeout?: number }) {
    const id = `toast-${++this.counter}`;
    const newToast: Toast = {
      id,
      type,
      title,
      message,
      createdAt: Date.now(),
      timeout,
    };

    this.toasts = [...this.toasts, newToast];

    if (timeout > 0) {
      setTimeout(() => this.dismissToast(id), timeout);
    }

    return id;
  }

  dismissToast(id: string) {
    this.toasts = this.toasts.filter((t) => t.id !== id);
  }
}

export const toast = new ToastStore();
