import assert from 'node:assert/strict';
import fs from 'node:fs';
import path from 'node:path';
import test from 'node:test';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const html = fs.readFileSync(path.join(__dirname, 'index.html'), 'utf8');
await import('./status.js');

const { createStatusController } = globalThis.__SETTLIQ_STATUS__;

function makeElement(id) {
  let _textContent = '';
  const announcements = [];
  const classListSet = new Set();
  const attrs = new Map();

  return {
    id,
    className: '',
    innerHTML: '',
    children: [],
    announcements,
    set textContent(val) {
      _textContent = String(val);
      announcements.push(_textContent);
    },
    get textContent() {
      return _textContent;
    },
    appendChild(child) {
      this.children.push(child);
    },
    setAttribute(k, v) {
      attrs.set(k, v);
    },
    getAttribute(k) {
      return attrs.get(k);
    },
    classList: {
      add(c) { classListSet.add(c); },
      remove(c) { classListSet.delete(c); },
      contains(c) { return classListSet.has(c); },
    },
  };
}

function makeDoc() {
  const elements = new Map([
    ['overall-badge', makeElement('overall-badge')],
    ['overall-text', makeElement('overall-text')],
    ['status-announcer', makeElement('status-announcer')],
    ['incident-banner', makeElement('incident-banner')],
    ['incident-text', makeElement('incident-text')],
    ['components-card', makeElement('components-card')],
    ['last-updated', makeElement('last-updated')],
    ['upstream-observed', makeElement('upstream-observed')],
  ]);

  return {
    elements,
    getElementById(id) {
      return elements.get(id) ?? null;
    },
    createElement(tag) {
      return makeElement(tag);
    },
  };
}

test('index.html exposes a targeted live region and keeps components navigable', () => {
  assert.match(
    html,
    /<div[^>]*id="status-announcer"[^>]*role="status"[^>]*aria-live="polite"[^>]*aria-atomic="true"/,
  );
  assert.doesNotMatch(
    html,
    /<div[^>]*id="components-card"[^>]*aria-live=/,
  );
  assert.match(
    html,
    /<div[^>]*id="components-card"[^>]*role="region"[^>]*aria-label="Service components"/,
  );
});

test('announces healthy to degraded transition once and does not repeat on routine refreshes', async () => {
  const doc = makeDoc();
  let currentPayload = {
    status: 'up',
    timestamp: new Date().toISOString(),
    components: {
      database: { status: 'up', latency: 12 },
      stellar: { status: 'up', latency: 20 },
    },
  };

  const stubFetch = async () =>
    new Response(JSON.stringify(currentPayload), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });

  const controller = createStatusController(doc, stubFetch, '/api/status');
  const announcer = doc.getElementById('status-announcer');

  // Initial load: healthy
  await controller.fetchStatus();
  assert.deepEqual(announcer.announcements, ['Service status: All systems operational']);

  // Routine refresh while still healthy: no new announcement
  await controller.fetchStatus();
  await controller.fetchStatus();
  assert.deepEqual(announcer.announcements, ['Service status: All systems operational']);

  // Transition healthy -> degraded: announced once
  currentPayload = {
    status: 'degraded',
    timestamp: new Date().toISOString(),
    components: {
      database: { status: 'up', latency: 12 },
      stellar: { status: 'degraded', latency: 450 },
    },
  };
  await controller.fetchStatus();
  assert.deepEqual(announcer.announcements, [
    'Service status: All systems operational',
    'Service status: Degraded performance',
  ]);

  // Routine refresh while still degraded: no repeated interruption
  await controller.fetchStatus();
  await controller.fetchStatus();
  assert.equal(announcer.announcements.length, 2);

  // Recovery degraded -> healthy: announced once
  currentPayload = {
    status: 'up',
    timestamp: new Date().toISOString(),
    components: {
      database: { status: 'up', latency: 10 },
      stellar: { status: 'up', latency: 18 },
    },
  };
  await controller.fetchStatus();
  assert.deepEqual(announcer.announcements, [
    'Service status: All systems operational',
    'Service status: Degraded performance',
    'Service status: All systems operational',
  ]);
});
