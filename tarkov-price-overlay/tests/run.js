import { runTests } from "./harness.js";
import { loadWebUi } from "../src/WasmPanel.js";

const output = document.getElementById("results");
try {
    await loadWebUi();
    await import("./autoShot.test.js");
    await import("./backup.test.js");
    await import("./captureBox.test.js");
    await import("./cardFont.test.js");
    await import("./extractIcon.test.js");
    await import("./fleaLevel.test.js");
    await import("./greyTextStyle.test.js");
    await import("./lootFind.test.js");
    await import("./lootIcons.test.js");
    await import("./mapZoom.test.js");
    await import("./planDone.test.js");
    await import("./pmcSpawns.test.js");
    await import("./pmcThreat.test.js");
    await import("./priceAlarm.test.js");
    await import("./priceColor.test.js");
    await import("./questArrowFocus.test.js");
    await import("./questArrows.test.js");
    await import("./traderReset.test.js");
    await import("./valuation.test.js");
    await import("./version.test.js");
    await import("./view.test.js");
    await import("./party.test.js");
    await import("./rustApplication.test.js");
    await import("./overlay.test.js");
    await runTests(output);
} catch (error) {
    output.textContent += error.stack ?? String(error);
    output.dataset.status = "failed";
}
