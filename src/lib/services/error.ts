export interface AppError {
  type: 'Database' | 'Network' | 'Authentication' | 'Storage' | 'System' | 'Unknown';
  message: string;
}

export function handleError(error: unknown): AppError {
  if (typeof error === 'object' && error !== null) {
    if ('type' in error && 'message' in error) {
      return error as AppError;
    }
    if ('message' in error) {
      return { type: 'Unknown', message: (error as Error).message };
    }
  }

  if (typeof error === 'string') {
    return { type: 'Unknown', message: error };
  }

  return { type: 'Unknown', message: 'An unknown error occurred.' };
}
