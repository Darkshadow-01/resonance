import { z } from 'zod';

export const SubsonicResponseEnvelopeSchema = z.object({
  'subsonic-response': z
    .object({
      status: z.enum(['ok', 'failed']),
      version: z.string(),
      type: z.string().optional(),
      serverVersion: z.string().optional(),
      error: z
        .object({
          code: z.number(),
          message: z.string(),
        })
        .optional(),
    })
    .catchall(z.any()),
});
export type SubsonicResponseEnvelope = z.infer<typeof SubsonicResponseEnvelopeSchema>;
