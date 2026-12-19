const tests = [];

export function test(name, run) {
    tests.push({ name, run });
}

function equalObjects(actual, expected) {
    if (Object.is(actual, expected)) return true;
    if (!actual || !expected || typeof actual !== "object" || typeof expected !== "object") return false;
    if (Array.isArray(actual) !== Array.isArray(expected)) return false;
    const keys = Object.keys(actual);
    return keys.length === Object.keys(expected).length &&
        keys.every((key) => Object.hasOwn(expected, key) && equalObjects(actual[key], expected[key]));
}

function check(condition, message) {
    if (!condition) throw new Error(message);
}

export const assert = {
    ok: (actual, message) => check(Boolean(actual), message ?? `Expected a truthy value, got ${actual}`),
    equal: (actual, expected, message) => check(Object.is(actual, expected), message ?? `Expected ${expected}, got ${actual}`),
    notEqual: (actual, expected, message) => check(!Object.is(actual, expected), message ?? `Unexpected value ${actual}`),
    deepEqual: (actual, expected, message) => check(equalObjects(actual, expected), message ?? `Expected ${JSON.stringify(expected)}, got ${JSON.stringify(actual)}`),
    match: (actual, expression, message) => check(expression.test(actual), message ?? `Expected text to match ${expression}`),
};

export async function readFile(url) {
    const response = await fetch(url);
    if (!response.ok) throw new Error(`Could not read ${url}: ${response.status}`);
    return response.text();
}

export async function runTests(output) {
    let failed = 0;
    for (const { name, run } of tests) {
        try {
            await run();
            output.textContent += `PASS ${name}\n`;
        } catch (error) {
            failed++;
            output.textContent += `FAIL ${name}\n${error.stack ?? error}\n`;
        }
    }
    output.textContent += `${tests.length - failed}/${tests.length} passed\n`;
    output.dataset.status = failed ? "failed" : "passed";
}
