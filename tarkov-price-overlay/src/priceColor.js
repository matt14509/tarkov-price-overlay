import { rustUi } from "./WasmPanel.js";

export function itemPriceColorTier(fleaPrice, traderPrice, width, height) {
    return rustUi().item_price_color_tier(fleaPrice, traderPrice, width, height) ?? null;
}
