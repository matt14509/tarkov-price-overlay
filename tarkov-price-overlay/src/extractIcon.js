const THEMES = {
    pmc: {
        faction: "pmc",
        badge: "#05e299",
        text: "#15e63b",
        zoneFill: "rgba(5, 226, 153, 0.14)",
        labelClass: "ex-pmc",
    },
    scav: {
        faction: "scav",
        badge: "#e89c0c",
        text: "#e89c0c",
        zoneFill: "rgba(232, 156, 12, 0.16)",
        labelClass: "ex-scav",
    },
    shared: {
        faction: "shared",
        badge: "#1aa8e0",
        text: "#29b6f6",
        zoneFill: "rgba(26, 168, 224, 0.14)",
        labelClass: "ex-shared",
    },
};
export function extractFactionTheme(faction) {
    if (faction === "pmc" || faction === "scav")
        return THEMES[faction];
    return THEMES.shared;
}
export function isExtractVisible(faction, showPmc, showScav) {
    if (faction === "pmc")
        return showPmc;
    if (faction === "scav")
        return showScav;
    return showPmc || showScav;
}
export function extractBadgeSize(mini) {
    return mini ? { w: 12, h: 15 } : { w: 16, h: 20 };
}

export function extractTags(exit, t) {
    const rule = exit.rule ?? {};
    const tags = [];
    if (rule.untar) tags.push("UN");
    if (rule.gear === "gps") tags.push("GPS");
    if (rule.gear === "nopack") tags.push(t.exTagNoPack);
    if (rule.gear === "climb") tags.push(t.exTagClimb);
    if (rule.skill) tags.push(`${t[`exSkill${rule.skill.name}`] ?? rule.skill.name} ${rule.skill.level}`);
    if (rule.solo) tags.push(`${t.exTagSolo}${rule.solo === "unsure" ? "?" : ""}`);
    if (rule.late_min != null) tags.push(t.exTagMin.replace("{n}", rule.late_min));
    else if (rule.late) tags.push(t.exTagTime);
    if (rule.need) tags.push(t.exTagItem);
    if (exit.switch) tags.push("⚡");
    if (rule.pay) tags.push(`${rule.pay.currency}${rule.pay.amount.toLocaleString()}`);
    return tags.length ? ` (${tags.join("·")}${rule.unsure ? "?" : ""})` : "";
}

export function extractRulesText(rule, t) {
    const lines = [];
    if (rule.untar) lines.push(t.exRuleUntar);
    if (rule.late_min != null) lines.push(t.exRuleLate.replace("{n}", rule.late_min));
    else if (rule.late) lines.push(t.exRuleLateAny);
    if (rule.solo) lines.push(rule.solo === "unsure" ? `${t.exRuleSolo} (${t.exRuleUnsure})` : t.exRuleSolo);
    if (rule.skill) lines.push(t.exRuleSkill.replace("{name}", t[`exSkill${rule.skill.name}`] ?? rule.skill.name).replace("{n}", rule.skill.level));
    if (rule.gear === "gps") lines.push(t.exRuleGps);
    if (rule.gear === "nopack") lines.push(t.exRuleNoPack);
    if (rule.gear === "climb") lines.push(t.exRuleClimb);
    if (rule.pay) lines.push(t.exRulePay.replace("{n}", `${rule.pay.currency}${rule.pay.amount.toLocaleString()}`));
    if (rule.need) lines.push(t.exRuleNeed.replace("{name}", `${rule.need.name}${rule.need.n > 1 ? ` ×${rule.need.n}` : ""}`));
    return lines.length ? `${lines.join(" · ")}${rule.unsure ? ` (${t.exRuleUnsure})` : ""}` : "";
}
export const EXTRACT_SHIELD = {
    viewBox: "0 0 24 28",
    outerFill: "#ffffff",
    innerStroke: "#0b0e12",
    runnerFill: "#0b0e12",
    outerPath: "M 1.5 1.5 H 22.5 V 18.5 L 12 26.5 L 1.5 18.5 Z",
    innerPath: "M 3.2 3.2 H 20.8 V 17.6 L 12 24.4 L 3.2 17.6 Z",
    head: { cx: 12.8, cy: 6.8, r: 1.8 },
    runnerStrokes: [
        { d: "M 12.1 9.2 L 11.4 13.8", width: 2.6 },
        { d: "M 7.1 12.2 L 8.9 9.7 L 12.1 10.0 L 14.8 9.6 L 16.9 7.8", width: 1.9 },
        { d: "M 7.4 18.8 L 10.0 16.2 L 11.4 13.8 L 15.3 15.0 L 14.8 19.1", width: 2.1 },
    ],
};
