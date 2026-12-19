import { rustUi } from "./WasmPanel.js";

export const DEFAULT_FLEA_FEE_RATES = [0.05, 0.05];
export const INTELLIGENCE_CENTER_ID = "5d484fdf654e7600691aadf8";
export const WEAK_ALTERNATIVES = 20;

export function fleaFeeDiscount(intelCenterLevel, hideoutMgmtLevel) {
    return rustUi().flea_fee_discount(intelCenterLevel, hideoutMgmtLevel);
}
export function fleaMarketFee(basePrice, sellPrice, rates = DEFAULT_FLEA_FEE_RATES, intelCenterLevel = 0, hideoutMgmtLevel = 0, count = 1, requireAll = false) {
    return rustUi().flea_market_fee(basePrice, sellPrice, rates, intelCenterLevel, hideoutMgmtLevel, count, requireAll) ?? null;
}
export function sellAdvice(input) {
    return rustUi().sell_advice(input);
}
export function stillNeeded(quests, hideout, hideoutLevels) {
    return rustUi().still_needed(quests, hideout, hideoutLevels);
}
