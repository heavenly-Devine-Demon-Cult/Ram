import { defineCollection } from 'astro:content';
import { glob } from 'astro/loaders';
import { z } from 'astro/zod';

const docs = defineCollection({
  loader: glob({ pattern: '**/*.{md,mdx}', base: './src/content/docs' }),
  schema: z.object({
    title: z.string(),
    description: z.string(),
    section: z.string(),
    order: z.number(),
    version: z.string().default('0.24'),
  }),
});

const tutorials = defineCollection({
  loader: glob({ pattern: '**/*.{md,mdx}', base: './src/content/tutorials' }),
  schema: z.object({
    title: z.string(),
    description: z.string(),
    order: z.number(),
    level: z.enum(['beginner', 'intermediate', 'advanced']).default('beginner'),
    duration: z.string().default('10 min'),
  }),
});

const examples = defineCollection({
  loader: glob({ pattern: '**/*.json', base: './src/content/examples' }),
  schema: z.object({
    title: z.string(),
    description: z.string(),
    language: z.enum(['sanskrit', 'english', 'mixed', 'devanagari']).default('sanskrit'),
    category: z.string(),
    order: z.number().default(0),
    code: z.string(),
    tags: z.array(z.string()).default([]),
  }),
});

export const collections = { docs, tutorials, examples };
