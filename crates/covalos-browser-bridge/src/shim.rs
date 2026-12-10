/// Inject as a top-level document initialization script. The host can dispatch
/// a serialized `BrowserRequest` through `window.__covalosBrowserBridge.dispatch`.
/// Request IDs may contain at most 128 UTF-16 code units.
///
/// `DrainConsole` emits zero or more `ConsoleEntry` events followed by an
/// `ActionResult`. `FindElements` and `WaitForSelector` are reserved by the
/// protocol and return an unsuccessful `ActionResult` in this shim.
pub const BRIDGE_SHIM_JS: &str = r#"
(() => {
    'use strict';
    if (window.top !== window || window.__covalosBrowserBridge) return;

    const maxConsoleEntries = 200;
    const maxSnapshotBytes = 32 * 1024;
    const encoder = new TextEncoder();
    const jsonBytes = (value) => encoder.encode(JSON.stringify(value)).length;
    const wellFormed = (text) => text.replace(/[\uD800-\uDFFF]/gu, '\uFFFD');
    const consoleEntries = [];
    let nextEntry = 0;

    function record(level, message) {
        consoleEntries[nextEntry] = {
            event: 'console_entry', level, message: wellFormed(message.slice(0, 2048))
        };
        nextEntry = (nextEntry + 1) % maxConsoleEntries;
    }

    function consoleText(value) {
        if (value instanceof Error) return String(value.message).slice(0, 2048);
        if (value !== null && typeof value === 'object') return '[object]';
        if (typeof value === 'function') return '[function]';
        return String(value).slice(0, 2048);
    }

    for (const [method, level] of [['warn', 'warn'], ['error', 'error']]) {
        const original = console[method];
        console[method] = function (...args) {
            try {
                record(level, args.slice(0, 16).map(consoleText).join(' '));
            } catch {
                record(level, '[unavailable]');
            }
            return Reflect.apply(original, this, args);
        };
    }
    window.addEventListener('error', (event) => {
        if (typeof event.message === 'string') record('error', event.message);
    });

    function visible(element) {
        return element.getClientRects().length > 0 &&
            (element.checkVisibility?.({ opacityProperty: true, visibilityProperty: true }) ??
                getComputedStyle(element).visibility === 'visible');
    }

    function stableSelector(element) {
        const path = [];
        for (let current = element; current; current = current.parentElement) {
            if (current.id) {
                const id = '#' + CSS.escape(current.id);
                const matches = document.querySelectorAll(id);
                if (matches.length === 1 && matches[0] === current) {
                    path.push(id);
                    break;
                }
            }
            if (current === document.documentElement) {
                path.push(':root');
                break;
            }
            let position = 1;
            for (let sibling = current.previousElementSibling; sibling; sibling = sibling.previousElementSibling) {
                position++;
            }
            path.push(':nth-child(' + position + ')');
        }
        return path.reverse().join(' > ');
    }

    function textWithinBudget(text, budget) {
        // The surrounding JSON already contains the quotes for an empty string.
        function boundary(length) {
            const last = text.charCodeAt(length - 1);
            const next = text.charCodeAt(length);
            return last >= 0xD800 && last <= 0xDBFF && next >= 0xDC00 && next <= 0xDFFF
                ? length - 1 : length;
        }
        let low = 0;
        let high = Math.min(text.length, budget);
        while (low < high) {
            const middle = Math.ceil((low + high) / 2);
            if (jsonBytes(text.slice(0, boundary(middle))) - 2 <= budget) low = middle;
            else high = middle - 1;
        }
        return text.slice(0, boundary(low));
    }

    function readDom(id) {
        const result = { event: 'dom_snapshot', text: '', elements: [], truncated: false };
        let available = maxSnapshotBytes - jsonBytes({ id, ...result });
        const body = document.body;
        if (!body) return result;
        // innerText falls back to textContent when the body is not rendered.
        const text = body.getClientRects().length ? wellFormed(body.innerText ?? '') : '';
        const reservedForText = jsonBytes(textWithinBudget(text, Math.floor(available / 2))) - 2;
        const interactives = 'a[href], button, input:not([type=hidden]), select, textarea, summary, ' +
            '[contenteditable]:not([contenteditable=false]), [role=button], [role=link], [tabindex]:not([tabindex="-1"])';
        for (const element of body.querySelectorAll(interactives)) {
            if (!visible(element)) continue;
            const label = element.getAttribute('aria-label') || element.innerText ||
                element.getAttribute('title') || element.getAttribute('placeholder') || '';
            const entry = { selector: stableSelector(element), tag: element.localName, label: wellFormed(label.trim()) };
            const bytes = jsonBytes(entry) + Number(result.elements.length > 0);
            if (bytes > available - reservedForText) {
                result.truncated = true;
                break;
            }
            result.elements.push(entry);
            available -= bytes;
        }
        result.text = textWithinBudget(text, available);
        result.truncated ||= result.text.length < text.length;
        return result;
    }

    function action(ok, message = null) {
        return { event: 'action_result', ok, message };
    }

    function typeText(element, text) {
        if (typeof text !== 'string') return action(false, 'Expected text');
        if (element.isContentEditable) {
            element.focus();
            element.textContent = text;
        } else {
            let prototype;
            if (element instanceof HTMLTextAreaElement) prototype = HTMLTextAreaElement.prototype;
            if (element instanceof HTMLInputElement && /^(text|search|email|tel|url|password)$/.test(element.type)) {
                prototype = HTMLInputElement.prototype;
            }
            if (!prototype || element.readOnly) return action(false, 'Element is not editable');
            element.focus();
            Object.getOwnPropertyDescriptor(prototype, 'value').set.call(element, text);
        }
        element.dispatchEvent(new Event('input', { bubbles: true, composed: true }));
        return action(true);
    }

    function dispatch(request) {
        if (typeof request?.id !== 'string' || request.id.length > 128) return;
        const { id, command, selector } = request;
        const send = (event) => window.ipc.postMessage(JSON.stringify({ id, ...event }));
        try {
            switch (command) {
                case 'read_dom':
                    return send(readDom(id));
                case 'drain_console': {
                    const start = consoleEntries.length === maxConsoleEntries ? nextEntry : 0;
                    const entries = consoleEntries.splice(0);
                    nextEntry = 0;
                    for (let i = 0; i < entries.length; i++) send(entries[(start + i) % entries.length]);
                    return send(action(true));
                }
                case 'click':
                case 'type_text': {
                    if (typeof selector !== 'string') return send(action(false, 'Expected a selector'));
                    const element = document.querySelector(selector);
                    if (!element || !visible(element) || element.closest('[inert], [aria-disabled=true]') || element.matches(':disabled')) {
                        return send(action(false, 'Element is unavailable'));
                    }
                    if (command === 'type_text') return send(typeText(element, request.text));
                    if (typeof element.click !== 'function') return send(action(false, 'Element is not clickable'));
                    element.click();
                    return send(action(true));
                }
                default:
                    return send(action(false, 'Unsupported command'));
            }
        } catch {
            send(action(false, 'Command failed'));
        }
    }

    Object.defineProperty(window, '__covalosBrowserBridge', { value: Object.freeze({ dispatch }) });
})();
"#;
