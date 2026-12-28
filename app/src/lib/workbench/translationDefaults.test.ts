import { expect, test } from 'bun:test';
import { isDefaultTuning, translationDefaults, type Tuning } from './translationDefaults';

const defaults: Tuning = { translation: { ...translationDefaults }, compact_short_batches: true };

test('the settings can go back to their defaults once one of them differs', () => {
  expect(isDefaultTuning(defaults)).toBe(true);
  const skipping = (skip_mods: string[]): Tuning => ({ ...defaults, translation: { ...defaults.translation, skip_mods } });
  expect(isDefaultTuning(skipping([]))).toBe(true);
  expect(isDefaultTuning(skipping(['jade']))).toBe(false);
  expect(isDefaultTuning({ ...defaults, translation: { ...defaults.translation, budget_usd: 5 } })).toBe(false);
  expect(isDefaultTuning({ ...defaults, compact_short_batches: false })).toBe(false);
});
