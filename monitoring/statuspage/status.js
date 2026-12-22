(function (root) {
  'use strict';

  const POLL_INTERVAL_MS = 60_000;
  const FRESHNESS_THRESHOLD_MS = 5 * 60_000;

  const COMPONENT_META = {
    api:      { label: 'API',               description: 'REST & GraphQL endpoints' },
    database: { label: 'Database',          description: 'Primary data store' },
    stellar:  { label: 'Stellar',           description: 'Stellar Horizon connectivity' },
    soroban:  { label: 'Soroban',           description: 'Soroban RPC connectivity' },
    redis:    { label: 'Cache',             description: 'Redis cache layer' },
    worker:   { label: 'Background Worker', description: 'Async job processing' },
    rpc:      { label: 'RPC Provider',      description: 'Blockchain RPC connectivity' },
    disk:     { label: 'Disk',              description: 'Storage capacity' },
    memory:   { label: 'Memory',            description: 'Runtime memory' },
  };

  const STATUS_LABELS = {
    ok:       'Operational',
    degraded: 'Degraded',
    down:     'Outage',
    unknown:  'Unknown',
  };

  function normalizeStatus(raw) {
    if (raw && typeof raw === 'object') {
      raw = raw.status || raw.state;
    }
    const value = String(raw || '').toLowerCase();
    if (value === 'ok' || value === 'healthy' || value === 'up' || value === 'operational') return 'ok';
    if (value === 'degraded' || value === 'warn' || value === 'warning') return 'degraded';
    if (value === 'down' || value === 'error' || value === 'unhealthy' || value === 'outage') return 'down';
    return 'unknown';
  }

  function computeOverall(components) {
    const statuses = Object.values(components || {}).map(normalizeStatus);
    if (statuses.length === 0) return 'unknown';
    if (statuses.includes('down')) return 'down';
    if (statuses.includes('degraded')) return 'degraded';
    if (statuses.every((s) => s === 'ok')) return 'ok';
    return 'unknown';
  }

  function overallPresentation(overall) {
    if (overall === 'ok') {
      return { state: 'healthy', text: 'All systems operational' };
    }
    if (overall === 'degraded') {
      return { state: 'degraded', text: 'Degraded performance' };
    }
    if (overall === 'down') {
      return { state: 'down', text: 'Major outage' };
    }
    return { state: 'loading', text: 'Status unknown' };
  }

  function createStatusController(doc, fetchImpl, apiBase) {
    const $ = (id) => doc.getElementById(id);
    let lastAnnouncedState = null;

    function setOverall(state, text) {
      const badge = $('overall-badge');
      const overallText = $('overall-text');
      const announcer = $('status-announcer');

      if (badge) {
        badge.className = 'overall-badge ' + state;
      }
      if (overallText) {
        overallText.textContent = text;
      }

      // Announce only on meaningful state transitions so routine polling
      // refreshes do not repeatedly interrupt assistive technology.
      if (announcer && state !== lastAnnouncedState) {
        announcer.textContent = 'Service status: ' + text;
        lastAnnouncedState = state;
      }
    }

    function showIncident(message) {
      const banner = $('incident-banner');
      const textEl = $('incident-text');
      if (!banner) return;

      if (message) {
        if (textEl) textEl.textContent = message;
        banner.classList.add('visible');
      } else {
        banner.classList.remove('visible');
      }
    }

    function renderComponents(components) {
      const card = $('components-card');
      if (!card) return;
      card.innerHTML = '';

      const entries = Object.entries(components || {});
      if (entries.length === 0) {
        const row = doc.createElement('div');
        row.className = 'component-row';
        const empty = doc.createElement('div');
        empty.className = 'component-name';
        empty.textContent = 'No components reported';
        row.appendChild(empty);
        card.appendChild(row);
        return;
      }

      for (const [key, raw] of entries) {
        const meta = COMPONENT_META[key] || { label: key, description: '' };
        const status = normalizeStatus(raw);

        const row = doc.createElement('div');
        row.className = 'component-row';

        const left = doc.createElement('div');
        const name = doc.createElement('div');
        name.className = 'component-name';
        name.textContent = meta.label;
        left.appendChild(name);
        if (meta.description) {
          const desc = doc.createElement('div');
          desc.className = 'component-meta';
          desc.textContent = meta.description;
          left.appendChild(desc);
        }

        const right = doc.createElement('div');
        right.className = 'component-status status-' + status;
        const indicator = doc.createElement('span');
        indicator.className = 'status-indicator ' + status;
        indicator.setAttribute('aria-hidden', 'true');
        const label = doc.createElement('span');
        label.textContent = STATUS_LABELS[status] || STATUS_LABELS.unknown;
        right.appendChild(indicator);
        right.appendChild(label);

        row.appendChild(left);
        row.appendChild(right);
        card.appendChild(row);
      }
    }

    function renderFailure(message) {
      setOverall('down', 'Status unavailable');
      showIncident(message || 'Unable to reach the status endpoint. Please try again.');
      renderComponents({});
      const updated = $('last-updated');
      if (updated) {
        updated.textContent = 'Last checked: ' + new Date().toLocaleTimeString();
      }
    }

    async function fetchStatus() {
      try {
        const response = await fetchImpl(apiBase, {
          headers: { Accept: 'application/json' },
          cache: 'no-store',
        });

        if (!response.ok) {
          throw new Error('Status endpoint returned HTTP ' + response.status);
        }

        const data = await response.json();
        const components = data.components || data.services || {};
        const overall = normalizeStatus(data.status || computeOverall(components));
        const presentation = overallPresentation(overall);

        renderComponents(components);
        setOverall(presentation.state, presentation.text);

        if (overall === 'degraded') {
          showIncident(data.message || 'Some components are experiencing degraded performance.');
        } else if (overall === 'down') {
          showIncident(data.message || 'One or more components are down.');
        } else {
          showIncident(data.message || null);
        }

        const updated = $('last-updated');
        if (updated) {
          updated.textContent = 'Last checked: ' + new Date().toLocaleTimeString();
        }
        const observed = $('upstream-observed');
        if (observed && data.timestamp) {
          const ageMs = Date.now() - Date.parse(data.timestamp);
          const staleSuffix = Number.isFinite(ageMs) && ageMs > FRESHNESS_THRESHOLD_MS ? ' (stale)' : '';
          observed.textContent = 'Upstream observed: ' + data.timestamp + staleSuffix;
        }
      } catch (err) {
        renderFailure(err && err.message ? err.message : null);
      }
    }

    return {
      fetchStatus,
      setOverall,
      getLastAnnouncedState: () => lastAnnouncedState,
    };
  }

  root.__SETTLIQ_STATUS__ = {
    createStatusController,
    normalizeStatus,
    computeOverall,
  };

  if (typeof document !== 'undefined' && document.getElementById('overall-badge')) {
    const apiBase = root.__API_BASE__ || '/api/status';
    const controller = createStatusController(document, root.fetch.bind(root), apiBase);
    const refreshBtn = document.getElementById('refresh-btn');
    if (refreshBtn) {
      refreshBtn.addEventListener('click', () => {
        controller.fetchStatus();
      });
    }
    controller.fetchStatus();
    root.setInterval(() => controller.fetchStatus(), POLL_INTERVAL_MS);
  }
})(typeof globalThis !== 'undefined' ? globalThis : window);
