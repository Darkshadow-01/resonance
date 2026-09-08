export interface Toast {
  id: string;
  type: 'success' | 'error' | 'info' | 'warning';
  title: string;
  message: string;
  createdAt: number;
  timeout: number;
}

class ToastStore {
  toasts: Toast[] = $state([]);
  private counter = 0;

  showToast({ type, title, message, timeout = 5000 }: Omit<Toast, 'id' | 'createdAt'>) {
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

  success(title: string, message: string, timeout?: number) {
    return this.showToast({ type: 'success', title, message, timeout: timeout ?? 5000 });
  }

  error(title: string, message: string, timeout?: number) {
    return this.showToast({ type: 'error', title, message, timeout: timeout ?? 5000 });
  }

  info(title: string, message: string, timeout?: number) {
    return this.showToast({ type: 'info', title, message, timeout: timeout ?? 5000 });
  }

  warning(title: string, message: string, timeout?: number) {
    return this.showToast({ type: 'warning', title, message, timeout: timeout ?? 5000 });
  }
}

export const toast = new ToastStore();
