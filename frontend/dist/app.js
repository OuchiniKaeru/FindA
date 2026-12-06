// FindA GUI ランタイム（TypeScript ソース frontend/src/main.ts のビルド済み相当）。
const $ = (id) => document.getElementById(id);
const tauriCore = () => window.__TAURI__ && window.__TAURI__.core;

async function invoke(command, args = {}) {
  const core = tauriCore();
  if (!core) throw new Error('Tauri API is not available');
  return core.invoke(command, args);
}

const state = {
  results: [],
  selected: null,
  requestId: 0,
  debounceMs: 200,
  sortKey: null,
  sortDir: 'asc',
  timer: null,
  contentExtensions: [],
};

function formatSize(bytes) {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = Number(bytes || 0);
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  return unit === 0 ? `${Math.round(value)} ${units[unit]}` : `${value.toFixed(1)} ${units[unit]}`;
}

function formatDate(ms) {
  if (!ms) return '';
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleString();
}

function sortedResults() {
  const items = state.results.slice();
  if (!state.sortKey) return items;
  const key = state.sortKey;
  const dir = state.sortDir === 'asc' ? 1 : -1;
  items.sort((a, b) => {
    let av = a[key];
    let bv = b[key];
    if (key === 'name' || key === 'path') {
      av = String(av || '').toLowerCase();
      bv = String(bv || '').toLowerCase();
    }
    if (av === bv) return 0;
    return av > bv ? dir : -dir;
  });
  return items;
}

function render() {
  const body = $('results-body');
  body.innerHTML = '';
  for (const item of sortedResults()) {
    const row = document.createElement('tr');
    row.dataset.path = item.path;
    if (state.selected === item.path) row.classList.add('selected');
    const name = document.createElement('td');
    name.textContent = item.name;
    name.className = `name ${item.type === 'directory' ? 'folder' : ''}`;
    const path = document.createElement('td');
    path.textContent = item.path;
    path.className = 'path';
    const size = document.createElement('td');
    size.textContent = item.type === 'directory' ? '' : formatSize(item.size);
    const modified = document.createElement('td');
    modified.textContent = formatDate(item.modified_at);
    row.append(name, path, size, modified);
    row.addEventListener('click', () => {
      state.selected = item.path;
      render();
    });
    row.addEventListener('dblclick', () => runAction('open', item.path));
    row.addEventListener('contextmenu', (event) => {
      event.preventDefault();
      state.selected = item.path;
      render();
      showContextMenu(event.clientX, event.clientY);
    });
    body.appendChild(row);
  }
  $('status-count').textContent = `${state.results.length} results`;
}

async function doSearch() {
  if (!$('query').value.trim()) {
    state.results = [];
    render();
    $('status-mode').textContent = 'Index Ready';
    $('status-time').textContent = '0 ms';
    return;
  }
  const requestId = ++state.requestId;
  const args = {
    query: $('query').value,
    mode: $('mode').value,
    file_type: $('type').value,
    limit: Number($('limit').value),
  };
  const extension = $('extension').value.trim();
  const root = $('root').value.trim();
  if (extension) args.extension = extension;
  if (root) args.root = root;
  args.content = $('content').checked;
  try {
    const response = await invoke('search', args);
    if (requestId !== state.requestId) return; // 古いリクエストの結果を破棄
    state.results = response.results || [];
    render();
    $('status-count').textContent = `${response.total} results`;
    $('status-mode').textContent = response.mode;
    $('status-time').textContent = `${response.elapsed_ms} ms`;
  } catch (error) {
    if (requestId !== state.requestId) return;
    state.results = [];
    render();
    const text = String(error);
    $('status-count').textContent = text.includes('index is not available')
      ? 'no index — add a root and build the index'
      : `error: ${text}`;
  }
}

function scheduleSearch() {
  clearTimeout(state.timer);
  state.timer = setTimeout(doSearch, state.debounceMs);
}

async function runAction(action, path) {
  if (!path) return;
  try {
    if (action === 'open') await invoke('open_path', { path });
    else if (action === 'reveal') await invoke('reveal_path', { path });
    else if (action === 'copy') await navigator.clipboard.writeText(path);
    else if (action === 'verify') {
      const exists = await invoke('verify_path', { path });
      $('status-count').textContent = exists ? 'path exists' : 'path not found';
    }
  } catch (error) {
    $('status-count').textContent = `error: ${error}`;
  }
}

function showContextMenu(x, y) {
  const menu = $('context-menu');
  menu.style.left = `${Math.min(x, window.innerWidth - 220)}px`;
  menu.style.top = `${Math.min(y, window.innerHeight - 180)}px`;
  menu.classList.remove('hidden');
}

function hideContextMenu() {
  $('context-menu').classList.add('hidden');
}

function openModal(id) {
  $(id).classList.remove('hidden');
}

function closeModal(id) {
  $(id).classList.add('hidden');
}

async function openSettings() {
  try {
    const config = await invoke('get_config');
    $('cfg-roots').value = (config.roots || []).join('\n');
    $('cfg-exclude-folders').value = (config.exclude_folders || []).join(', ');
    $('cfg-exclude-patterns').value = (config.exclude_patterns || []).join(', ');
    $('cfg-hidden').checked = !!config.include_hidden;
    $('cfg-watch').checked = !!config.auto_watch;
    $('cfg-startup').checked = !!config.run_on_startup;
    $('cfg-tray').checked = !!config.tray_icon;
    $('cfg-integrity').value = config.periodic_integrity_check_hours ?? 24;
    $('cfg-parallelism').value = config.scan_parallelism ?? 0;
    $('cfg-debounce').value = config.search_debounce_ms ?? 200;
    $('cfg-content').checked = !!config.content_search_enabled;
    $('cfg-content-max').value = config.content_max_file_bytes ?? 2097152;
    state.contentExtensions = config.content_extensions || [];
    openModal('settings-panel');
  } catch (error) {
    $('status-count').textContent = `error: ${error}`;
  }
}

function splitList(value) {
  return value.split(/[,\n]/).map((item) => item.trim()).filter(Boolean);
}

async function saveSettings() {
  const config = {
    roots: splitList($('cfg-roots').value),
    exclude_folders: splitList($('cfg-exclude-folders').value),
    exclude_patterns: splitList($('cfg-exclude-patterns').value),
    include_hidden: $('cfg-hidden').checked,
    auto_watch: $('cfg-watch').checked,
    run_on_startup: $('cfg-startup').checked,
    tray_icon: $('cfg-tray').checked,
    periodic_integrity_check_hours: Number($('cfg-integrity').value),
    scan_parallelism: Number($('cfg-parallelism').value),
    watch_debounce_ms: 300,
    default_limit: 100,
    search_debounce_ms: Number($('cfg-debounce').value),
    content_search_enabled: $('cfg-content').checked,
    content_max_file_bytes: Number($('cfg-content-max').value),
    content_extensions: state.contentExtensions,
  };
  try {
    await invoke('save_config', { value: config });
    state.debounceMs = Math.max(50, config.search_debounce_ms);
    closeModal('settings-panel');
  } catch (error) {
    $('status-count').textContent = `error: ${error}`;
  }
}

async function refreshIndexInfo() {
  try {
    const stats = await invoke('get_stats');
    const roots = await invoke('list_roots');
    $('index-info').textContent = [
      `files: ${stats.file_count}`,
      `directories: ${stats.directory_count}`,
      `roots: ${stats.root_count}`,
      `db size: ${formatSize(stats.db_size_bytes)}`,
      `last update: ${formatDate(stats.last_updated_at)}`,
      `watch: ${stats.watch_running ? 'running' : 'stopped'}`,
      `root paths:\n${(roots || []).map((r) => '  ' + r.path).join('\n') || '  (none)'}`,
    ].join('\n');
  } catch (error) {
    $('index-info').textContent = String(error);
  }
}

async function runIndexCommand(command) {
  $('index-progress').classList.remove('hidden');
  $('index-progress').textContent = 'Working...';
  try {
    await invoke(command);
    await refreshIndexInfo();
  } catch (error) {
    $('index-info').textContent = String(error);
  } finally {
    $('index-progress').classList.add('hidden');
    scheduleSearch();
  }
}

function wireEvents() {
  for (const id of ['query', 'mode', 'type', 'extension', 'root', 'limit']) {
    const element = $(id);
    element.addEventListener('input', scheduleSearch);
    element.addEventListener('change', scheduleSearch);
  }
  $('query').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') {
      clearTimeout(state.timer);
      doSearch();
    }
  });

  document.querySelectorAll('th.sortable').forEach((header) => {
    header.addEventListener('click', () => {
      const key = header.dataset.sort;
      state.sortDir = state.sortKey === key && state.sortDir === 'asc' ? 'desc' : 'asc';
      state.sortKey = key;
      render();
    });
  });

  $('settings-btn').addEventListener('click', openSettings);
  $('settings-save').addEventListener('click', saveSettings);
  $('index-btn').addEventListener('click', async () => {
    await refreshIndexInfo();
    openModal('index-panel');
  });
  $('idx-build').addEventListener('click', () => runIndexCommand('build_index'));
  $('idx-update').addEventListener('click', () => runIndexCommand('update_index'));
  $('idx-rebuild').addEventListener('click', () => runIndexCommand('rebuild_index'));

  document.querySelectorAll('.close').forEach((button) => {
    button.addEventListener('click', () => closeModal(button.dataset.close));
  });
  document.querySelectorAll('#context-menu button').forEach((button) => {
    button.addEventListener('click', () => {
      const path = state.selected;
      hideContextMenu();
      runAction(button.dataset.action, path);
    });
  });
  document.addEventListener('click', (event) => {
    if (!event.target.closest('#context-menu')) hideContextMenu();
  });
  window.addEventListener('blur', hideContextMenu);
}

async function init() {
  wireEvents();
  try {
    const config = await invoke('get_config');
    state.debounceMs = Math.max(50, Number(config.search_debounce_ms) || 200);
  } catch (_) {
    // 設定が読めない場合は既定値を使う
  }
  doSearch();
}

init();
