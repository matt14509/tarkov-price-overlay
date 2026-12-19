import { assert, test } from "./harness.js";
import { element, effect, fragment, mount, reference, state } from "../src/view.js";

const nextRender = () => Promise.resolve();

test("state updates preserve controlled inputs, DOM references, and effect lifetimes", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const calls = [];
    function View() {
        const [value, setValue] = state("initial");
        const input = reference(null);
        effect(() => {
            calls.push(["mount", input.current.value]);
            return () => calls.push(["cleanup"]);
        }, []);
        return element("input", { ref: input, value, onChange: (event) => setValue(event.target.value) });
    }
    const unmount = mount(root, element(View));
    const input = root.querySelector("input");
    input.focus();
    input.value = "changed";
    input.dispatchEvent(new Event("input", { bubbles: true }));
    await nextRender();
    assert.equal(root.querySelector("input"), input);
    assert.equal(input.value, "changed");
    assert.equal(document.activeElement, input);
    assert.deepEqual(calls, [["mount", "initial"]]);
    unmount();
    assert.deepEqual(calls, [["mount", "initial"], ["cleanup"]]);
    root.remove();
});

test("keyed views keep their own state while reordering, and removed views clean up", async () => {
    const root = document.createElement("div");
    let update;
    const removed = [];
    function Row({ id }) {
        const [count, setCount] = state(0);
        effect(() => () => removed.push(id), []);
        return element("button", { onClick: () => setCount((n) => n + 1) }, `${id}:${count}`);
    }
    function View() {
        const [ids, setIds] = state(["a", "b", "c"]);
        update = setIds;
        return element("div", null, ids.map((id) => element(Row, { key: id, id })));
    }
    const unmount = mount(root, element(View));
    const button = root.querySelectorAll("button")[1];
    button.click();
    await nextRender();
    update(["b", "a"]);
    await nextRender();
    assert.equal(root.querySelector("button"), button);
    assert.equal(button.textContent, "b:1");
    assert.deepEqual(removed, ["c"]);
    unmount();
});

test("Rust-owned DOM survives browser view renders and receives a cleanup", async () => {
    const root = document.createElement("div");
    let update;
    let mounted;
    let cleanup = false;
    function Panel() {
        const host = reference(null);
        effect(() => {
            mounted = document.createElement("span");
            host.current.append(mounted);
            return () => { cleanup = true; mounted.remove(); };
        }, []);
        return element("div", { ref: host, className: "panel" });
    }
    function View() {
        const [count, setCount] = state(1);
        update = setCount;
        return element(fragment, null, element("span", null, String(count)), count > 0 && element(Panel));
    }
    const unmount = mount(root, element(View));
    assert.equal(root.querySelector(".panel span"), mounted);
    update(2);
    await nextRender();
    assert.equal(root.querySelector(".panel span"), mounted);
    update(0);
    await nextRender();
    assert.ok(cleanup);
    unmount();
});

test("SVG elements, style units and DOM events use browser semantics", () => {
    const root = document.createElement("div");
    let calls = 0;
    const unmount = mount(root, element("svg", { viewBox: "0 0 16 16", style: { width: 20, opacity: 0.5 } },
        element("path", { strokeWidth: 2, onDoubleClick: () => calls++, d: "M0 0 L16 16" })));
    const svg = root.querySelector("svg");
    const path = svg.querySelector("path");
    assert.equal(path.namespaceURI, "http://www.w3.org/2000/svg");
    assert.equal(path.getAttribute("stroke-width"), "2");
    assert.equal(svg.style.width, "20px");
    assert.equal(svg.style.opacity, "0.5");
    path.dispatchEvent(new MouseEvent("dblclick"));
    assert.equal(calls, 1);
    unmount();
});
