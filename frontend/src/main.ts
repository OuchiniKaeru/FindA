// FindA GUI の TypeScript ソース。frontend/dist のapp.js と同じロジック。
interface SearchItem {
  name: string;
  path: string;
  type: 'file' | 'directory';
  extension: string | null;
  size: number;
  modified_at: number | null;
}

interface SearchResponse {
  total: number;
  elapsed_ms: number;
  mode: string;
  results: SearchItem[];
}

interface AppConfig {
  roots: string[];
  exclude_folders: string[];
  exclude_patterns: string[];
  include_hidden: boolean;
  auto_watch: boolean;
  run_on_startup: boolean;
  tray_icon: boolean;
  periodic_integrity_check_hours: number;
  scan_parallelism: number;
  watch_debounce_ms: number;
  default_limit: number;
  search_debounce_ms: number;
  content_search_enabled: boolean;
  content_max_file_bytes: number;
  content_extensions: string[];
}

const $ = (id: string): HTMLElement => document.getElementById(id)!;
const input = (id: string): HTMLInputElement => document.getElementById(id) as HTMLInputElement;
const core = () => (window as any).__TAURI__?.core;

async function invoke<T = any>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!core()) throw new Error('Tauri API is not available');
  return core().invoke(command, args) as Promise<T>;
}

const state = {
  results: [] as SearchItem[],
  selected: null as string | null,
  requestId: 0,
  debounceMs: 200,
  sortKey: null as string | null,
  sortDir: 'asc',
  timer: null as number | null,
  contentExtensions: [] as string[],
};

function formatSize(bytes: number | null): string {
  const units = ['B', 'KB', 'MB', 'GB', 'TB'];
  let value = Number(bytes || 0);
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) { value /= 1024; unit += 1; }
  return unit === 0 ? `${Math.round(value)} ${units[unit]}` : `${value.toFixed(1)} ${units[unit]}`;
}

function formatDate(ms: number | null): string {
  if (!ms) return '';
  const date = new Date(ms);
  return Number.isNaN(date.getTime()) ? '' : date.toLocaleString();
}

function sortedResults(): SearchItem[] {
  const items = state.results.slice();
  if (!state.sortKey) return items;
  const key = state.sortKey as keyof SearchItem;
  const dir = state.sortDir === 'asc' ? 1 : -1;
  items.sort((a, b) => {
    let av: any = a[key];
    let bv: any = b[key];
    if (typeof av === 'string') { av = av.toLowerCase(); bv = String(bv).toLowerCase(); }
    if (av === bv) return 0;
    return av > bv ? dir : -dir;
  });
  return items;
}

function render(): void {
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
    row.addEventListener('click', () => { state.selected = item.path; render(); });
    row.addEventListener('dblclick', () => void runAction('open', item.path));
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

async function doSearch(): Promise<void> {
  if (!input('query').value.trim()) {
    state.results = [];
    render();
    $('status-mode').textContent = 'Index Ready';
    $('status-time').textContent = '0 ms';
    return;
  }
  const requestId = ++state.requestId;
  const args: Record<string, unknown> = {
    query: input('query').value,
    mode: ($('mode') as HTMLSelectElement).value,
    file_type: ($('type') as HTMLSelectElement).value,
    limit: Number(($('limit') as HTMLSelectElement).value),
  };
  const extension = input('extension').value.trim();
  const root = input('root').value.trim();
  if (extension) args.extension = extension;
  if (root) args.root = root;
  args.content = ($('content') as HTMLInputElement).checked;
  try {
    const response = await invoke<SearchResponse>('search', args);
    if (requestId !== state.requestId) return; // 古い結果を破棄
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

function scheduleSearch(): void {
  if (state.timer !== null) clearTimeout(state.timer);
  state.timer = setTimeout(() => void doSearch(), state.debounceMs) as unknown as number;
}

async function runAction(action: string, path: string | null): Promise<void> {
  if (!path) return;
  try {
    if (action === 'open') await invoke('open_path', { path });
    else if (action === 'reveal') await invoke('reveal_path', { path });
    else if (action === 'copy') await navigator.clipboard.writeText(path);
    else if (action === 'verify') {
      const exists = await invoke<boolean>('verify_path', { path });
      $('status-count').textContent = exists ? 'path exists' : 'path not found';
    }
  } catch (error) {
    $('status-count').textContent = `error: ${error}`;
  }
}

function showContextMenu(x: number, y: number): void {
  const menu = $('context-menu');
  menu.style.left = `${Math.min(x, window.innerWidth - 220)}px`;
  menu.style.top = `${Math.min(y, window.innerHeight - 180)}px`;
  menu.classList.remove('hidden');
}

function closeModal(id: string): void { $(id).classList.add('hidden'); }

async function openSettings(): Promise<void> {
  try {
    const config = await invoke<AppConfig>('get_config');
    ($('cfg-roots') as HTMLTextAreaElement).value = (config.roots || []).join('\n');
    input('cfg-exclude-folders').value = (config.exclude_folders || []).join(', ');
    input('cfg-exclude-patterns').value = (config.exclude_patterns || []).join(', ');
    input('cfg-hidden').checked = !!config.include_hidden;
    input('cfg-watch').checked = !!config.auto_watch;
    input('cfg-startup').checked = !!config.run_on_startup;
    input('cfg-tray').checked = !!config.tray_icon;
    input('cfg-integrity').value = String(config.periodic_integrity_check_hours ?? 24);
    input('cfg-parallelism').value = String(config.scan_parallelism ?? 0);
    input('cfg-debounce').value = String(config.search_debounce_ms ?? 200);
    input('cfg-content').checked = !!config.content_search_enabled;
    input('cfg-content-max').value = String(config.content_max_file_bytes ?? 2097152);
    state.contentExtensions = config.content_extensions || [];
    $('settings-panel').classList.remove('hidden');
  } catch (error) {
    $('status-count').textContent = `error: ${error}`;
  }
}

function splitList(value: string): string[] {
  return value.split(/[,\n]/).map((item) => item.trim()).filter(Boolean);
}

async function saveSettings(): Promise<void> {
  const config = {
    roots: splitList(($('cfg-roots') as HTMLTextAreaElement).value),
    exclude_folders: splitList(input('cfg-exclude-folders').value),
    exclude_patterns: splitList(input('cfg-exclude-patterns').value),
    include_hidden: input('cfg-hidden').checked,
    auto_watch: input('cfg-watch').checked,
    run_on_startup: input('cfg-startup').checked,
    tray_icon: input('cfg-tray').checked,
    periodic_integrity_check_hours: Number(input('cfg-integrity').value),
    scan_parallelism: Number(input('cfg-parallelism').value),
    watch_debounce_ms: 300,
    default_limit: 100,
    search_debounce_ms: Number(input('cfg-debounce').value),
    content_search_enabled: input('cfg-content').checked,
    content_max_file_bytes: Number(input('cfg-content-max').value),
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

async function refreshIndexInfo(): Promise<void> {
  try {
    const stats = await invoke<any>('get_stats');
    const roots = await invoke<any[]>('list_roots');
    $('index-info').textContent = [
      `files: ${stats.file_count}`, `directories: ${stats.directory_count}`,
      `roots: ${stats.root_count}`, `db size: ${formatSize(stats.db_size_bytes)}`,
      `last update: ${formatDate(stats.last_updated_at)}`,
      `watch: ${stats.watch_running ? 'running' : 'stopped'}`,
      `root paths:\n${roots.map((r) => '  ' + r.path).join('\n') || '  (none)'}`,
    ].join('\n');
  } catch (error) {
    $('index-info').textContent = String(error);
  }
}

async function runIndexCommand(command: string): Promise<void> {
  $('index-progress').classList.remove('hidden');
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

function wireEvents(): void {
  for (const id of ['query', 'mode', 'type', 'extension', 'root', 'limit']) {
    const element = $(id);
    element.addEventListener('input', scheduleSearch);
    element.addEventListener('change', scheduleSearch);
  }
  input('query').addEventListener('keydown', (event) => {
    if (event.key === 'Enter') { if (state.timer !== null) clearTimeout(state.timer); void doSearch(); }
  });
  document.querySelectorAll<HTMLElement>('th.sortable').forEach((header) => {
    header.addEventListener('click', () => {
      const key = header.dataset.sort!;
      state.sortDir = state.sortKey === key && state.sortDir === 'asc' ? 'desc' : 'asc';
      state.sortKey = key;
      render();
    });
  });
  $('settings-btn').addEventListener('click', () => void openSettings());
  $('settings-save').addEventListener('click', () => void saveSettings());
  $('index-btn').addEventListener('click', async () => {
    await refreshIndexInfo();
    $('index-panel').classList.remove('hidden');
  });
  $('idx-build').addEventListener('click', () => void runIndexCommand('build_index'));
  $('idx-update').addEventListener('click', () => void runIndexCommand('update_index'));
  $('idx-rebuild').addEventListener('click', () => void runIndexCommand('rebuild_index'));
  document.querySelectorAll<HTMLElement>('.close').forEach((button) => {
    button.addEventListener('click', () => closeModal(button.dataset.close!));
  });
  document.querySelectorAll<HTMLElement>('#context-menu button').forEach((button) => {
    button.addEventListener('click', () => {
      const path = state.selected;
      $('context-menu').classList.add('hidden');
      void runAction(button.dataset.action!, path);
    });
  });
  document.addEventListener('click', (event) => {
    if (!(event.target as HTMLElement).closest('#context-menu')) $('context-menu').classList.add('hidden');
  });
}

async function init(): Promise<void> {
  wireEvents();
  try {
    const config = await invoke<AppConfig>('get_config');
    state.debounceMs = Math.max(50, Number(config.search_debounce_ms) || 200);
  } catch { /* 既定値を使用 */ }
  await doSearch();
}

void init();
