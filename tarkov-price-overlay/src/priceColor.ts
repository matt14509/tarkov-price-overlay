export type PriceColorTier = "junk" | "common" | "good" | "rare" | "jackpot";

export function itemPriceColorTier(
  fleaPrice: number | null | undefined,
  traderPrice: number | null | undefined,
  width?: number | null,
  height?: number | null
): PriceColorTier | null {
  const price = fleaPrice ?? traderPrice ?? null;
  if (price == null || price <= 0) return null;
  const slots = width && height && width > 0 && height > 0 ? width * height : 1;
  const perSlot = price / slots;
  if (perSlot >= 100_000) return "jackpot";
  if (perSlot >= 50_000) return "rare";
  if (perSlot >= 25_000) return "good";
  if (perSlot >= 10_000) return "common";
  return "junk";
}
