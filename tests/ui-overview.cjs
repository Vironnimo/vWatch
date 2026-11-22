const test = require('node:test');
const assert = require('node:assert/strict');
const { app, fixture } = require('./ui-helpers.cjs');

const expose = `Object.assign(ui, { blockProjects, blockSafety, renderHandover, renderBoard,
  signals, openTaskResult, searchEntries, pickResult,
  search: query => { searchQ = query; return searchResults(); },
});`;
const facts = extra => ({ is_git: true, has_remote: true, remotes: [{ name: 'origin', url: 'https://example.test/repository' }], ahead: 0,
  dirty: { files: 0 }, branches: { unmerged: [] }, worktrees: { count: 0 }, ci: { state: 'green' }, ...extra });
const task = (id, status, projects = ['sample']) => ({ id, status, projects, source_id: `source:${id}`, title: `Task ${id}`, revision: 1 });
const countUnread = html => (html.match(/class="pill new">ungelesen</g) || []).length;
const fold = (a, id, open) => a.dispatch('toggle', { target: { dataset: { fold: id }, open } });

const proposal = (id, firstSeen, item = {}, extra = {}) => ({ id, scope: 'sample', kind: 'suggestion', first_seen: firstSeen, in_report: true,
  item: { id, title: `Proposal ${id}`, why: `Why ${id}`, ...item }, ...extra });
const settle = () => new Promise(resolve => setImmediate(resolve));
const clickRate = (a, id, value) => a.dispatch('click', { target: { closest: selector => selector === '[data-feed-rate]' ? { dataset: { feedItem: id, feedRate: value } } : null } });

test('Discover leads with waiting work before new ideas, then recommendations, Project voices and one routine line', async () => {
  const a = await app(undefined, expose), p = a.state.projects[0];
  p.card.personality = 'I finally keep my exports in order';
  p.facts = facts({ ci: { state: 'red' }, weekly: [0, 2, 5] });
  a.state.tasks = [task(2, 'review'), task(1, 'blocked'), task(3, 'assigned')];
  a.state.portfolio = { greeting: 'A short overview' };
  a.state.changes = { has_baseline: true, since: '2026-10-05T12:00:00Z', entries: [{ project: 'sample', kind: 'new', title: 'The export now works', target: { section: 'recent', date: '2026-10-27', title: 'The export now works', detail: 'Quotes: "safe" & <escaped>' } }] };
  a.state.proposals = [
    proposal('rec', '2026-10-06T10:00:00Z', { category: 'recommendation' }),
    proposal('idea', '2026-10-06T07:00:00Z', { category: 'idea' }),
    proposal('app', '2026-10-06T09:00:00Z', { why: undefined, pitch: 'A pitch for a new app' }, { scope: '@portfolio', kind: 'new_app' }),
    proposal('cleanup', '2026-10-06T11:00:00Z', { type: 'cleanup' }),
    proposal('old', '2026-10-04T10:00:00Z', { category: 'idea' }),
    proposal('gone', '2026-10-06T12:00:00Z', { category: 'idea' }, { in_report: false }),
  ];
  await a.ui.load(false);
  const html = a.node('#view').innerHTML, at = text => html.indexOf(text);
  assert.match(html, /Seit deinem letzten Besuch · 05\.10\.2026/);
  assert.match(html, /A short overview/);
  assert.match(html, /Neu seit deinem letzten Besuch <span class="count">3<\/span>/);
  const order = ['Task 1', 'Task 2', '3 Entscheidungen', 'data-round-start', 'Proposal app', 'Proposal idea', 'Proposal rec', 'I finally keep my exports in order', 'The export now works', 'class="feed-routine"'];
  for (let i = 0; i < order.length; i++) assert.ok(at(order[i]) >= 0 && (i === 0 || at(order[i - 1]) < at(order[i])), order[i]);
  // the most important blocked Task is visible without expanding; review rows keep their fold
  assert.match(html, /<details class="attention-row" data-fold="attention:1" open>/);
  assert.match(html, /<details class="attention-row" data-fold="attention:2">/);
  assert.match(html, /data-round-start>3 Entscheidungen nacheinander</);
  assert.match(html, /A pitch for a new app/);
  assert.match(html, /Neue App/);
  assert.doesNotMatch(html, /Proposal cleanup|Proposal old|Proposal gone|Task 3/);
  assert.match(html, /data-digest-project="sample" data-digest-target="\{&quot;section&quot;:&quot;recent&quot;/);
  assert.match(html, /&lt;escaped&gt;/);
  assert.doesNotMatch(html, /class="tile"|class="spark"|class="prog"|data-mod=/);
});

test('without new proposals Discover says so calmly and offers the three latest ideas', async () => {
  const a = await app(undefined, expose);
  a.state.changes = { has_baseline: true, since: '2026-10-06T12:00:00Z', entries: [] };
  a.state.proposals = [1, 2, 3, 4, 5].map(n => proposal(`i${n}`, `2026-10-0${n}T08:00:00Z`, { category: 'idea' }))
    .concat(proposal('rec', '2026-10-05T09:00:00Z', { category: 'recommendation' }));
  a.state.feedback.i5 = { value: 'down', at: '2026-10-05T10:00:00Z' };
  await a.ui.load(false);
  let html = a.node('#view').innerHTML;
  assert.doesNotMatch(html, /Neu seit deinem letzten Besuch|Seit deinem letzten Besuch ist nichts Neues/);
  assert.match(html, /Neueste Ideen/);
  assert.ok(html.indexOf('Proposal i4') < html.indexOf('Proposal i3') && html.indexOf('Proposal i3') < html.indexOf('Proposal i2'));
  assert.doesNotMatch(html, /Proposal i1|Proposal i5|Proposal rec|class="count"/);
  // the very first start has no previous session, so nothing counts as new
  a.state.changes = { has_baseline: false, since: '2026-10-01T00:00:00Z', entries: [] };
  await a.ui.load(false);
  html = a.node('#view').innerHTML;
  assert.match(html, /Ab deinem nächsten Besuch erscheinen hier neue Vorschläge\./);
  assert.match(html, /Neu seit deinem letzten Besuch/);
  assert.match(html, /Neueste Ideen/);
  assert.doesNotMatch(html, /Seit deinem letzten Besuch ·/);
});

test('rating in Discover sends the Ideas tab feedback call in one click and keeps the card in place', async () => {
  const ideas = await app(undefined, expose);
  ideas.state.prefs.style = 'ideas';
  await ideas.ui.load(false);
  await ideas.ui.setFeedback({ dataset: { item: 's1' } }, 'up');
  const plain = value => JSON.parse(JSON.stringify(value));
  const expected = plain(ideas.calls.find(c => c.command === 'set_feedback').args);
  const a = await app(undefined, expose);
  a.state.changes = { has_baseline: true, since: '2026-10-05T12:00:00Z', entries: [] };
  a.state.proposals = [proposal('s1', '2026-10-06T08:00:00Z', { title: 'Suggestion', type: 'feature' })];
  await a.ui.load(false);
  clickRate(a, 's1', 'up');
  await settle();
  assert.deepEqual(plain(a.calls.filter(c => c.command === 'set_feedback').map(c => c.args)), [expected]);
  const html = a.node('#view').innerHTML;
  assert.match(html, /class="feed-card rated"/);
  assert.match(html, /data-feed-rate="up" data-feed-item="s1" aria-pressed="true"/);
  assert.doesNotMatch(html, /data-draft="s1"/);
  clickRate(a, 's1', 'later');
  await settle();
  assert.equal(a.calls.filter(c => c.command === 'set_feedback').at(-1).args.until, '2026-10-14');
  assert.match(a.node('#view').innerHTML, /data-feed-rate="later" data-feed-item="s1" aria-pressed="true"/);
});

test('Project voices speak in their own words, ordered by how much each Project has to say', async () => {
  const a = await app(undefined, expose), base = structuredClone(fixture().projects[0]);
  const sample = a.state.projects[0];
  sample.card.personality = 'Small and steady';
  sample.item_persistence = [{ kind: 'question', id: 'q1', title: 'Question 1', days: 9, versions: 4 }];
  const busy = { ...structuredClone(base), id: 'busy', name: 'Busy' };
  busy.card.headline = 'Imports finally run unattended';
  const unread = { ...structuredClone(base), id: 'unread', name: 'Unread', card_unread: true }; unread.card.waiting_on_you = [];
  const silent = { ...structuredClone(base), id: 'silent', name: 'Silent' }; silent.card.waiting_on_you = [];
  a.state.projects.push(busy, unread, silent);
  a.state.feedback.q3 = { value: 'later', at: a.state.today, snoozed_until: '2999-01-01' };
  a.state.changes = { has_baseline: true, since: '2026-10-05T12:00:00Z', entries: [{ project: 'busy', kind: 'new', title: 'Unattended imports' }, { project: 'busy', kind: 'resolved', title: 'Old blocker' }] };
  await a.ui.load(false);
  const html = a.node('#view').innerHTML, voices = html.slice(html.indexOf('feed-voices'));
  const waiting = html.slice(html.indexOf('feed-waiting'), html.indexOf('feed-voices'));
  assert.match(waiting, /4 Entscheidungen/);
  assert.match(waiting, /data-round-start>4 Entscheidungen nacheinander</);
  const busyAt = voices.indexOf('data-open="busy"'), sampleAt = voices.indexOf('data-open="sample"'), unreadAt = voices.indexOf('data-open="unread"');
  assert.ok(busyAt >= 0 && busyAt < sampleAt && sampleAt < unreadAt);
  assert.doesNotMatch(voices, /data-open="silent"/);
  assert.match(voices, /class="voice-headline">Imports finally run unattended/);
  assert.match(voices, /class="voice-line">„Small and steady“/);
  assert.match(voices, /Unattended imports/);
  assert.match(voices, /seit 9 Tagen offen/);
  assert.doesNotMatch(voices, /data-round-start/);
  assert.doesNotMatch(voices.slice(sampleAt, unreadAt), /Question 3/);
});

test('routine upkeep stays one quiet line that leads to the Projects tab', async () => {
  const a = await app(undefined, expose), p = a.state.projects[0];
  p.facts = facts({ has_remote: false, worktrees: { count: 6 } });
  await a.ui.load(false);
  assert.doesNotMatch(a.node('#view').innerHTML, /feed-routine/);
  const missing = structuredClone(p); missing.id = 'missing'; missing.name = 'Missing project'; missing.facts = { is_git: false, error: 'path_missing' };
  a.state.projects.push(missing);
  p.facts = facts({ ci: { state: 'red' }, ahead: 40 });
  await a.ui.load(false);
  const html = a.node('#view').innerHTML, routine = html.slice(html.indexOf('class="feed-routine"'));
  assert.match(routine, /1 Projekt mit fehlendem Ordner/);
  assert.match(routine, /CI rot in 1 Projekt/);
  assert.match(routine, /1 Projekt mit nicht gepushten Commits/);
  assert.match(routine, /data-nav="board">Zu den Projekten</);
  assert.doesNotMatch(html, /data-attention-project|class="tile"/);
});

test('the window never acknowledges a reading state itself', () => {
  const fs = require('node:fs'), path = require('node:path'), folder = path.join(__dirname, '../ui');
  for (const file of fs.readdirSync(folder).filter(file => file.endsWith('.js') || file.endsWith('.html'))) {
    assert.doesNotMatch(fs.readFileSync(path.join(folder, file), 'utf8'), /mark_changes_read|data-changes-read|changes\.token/, file);
  }
});

test('Projects preserve the project voice and factual headline and leave statistics in detail views', async () => {
  const a = await app(undefined, expose), p = a.state.projects[0];
  a.state.prefs.style = 'board';
  p.card.personality = 'I finally understand my exported files';
  p.card.headline = 'Import and export now share the same format';
  p.card.vision = { progress_pct: 87, progress_note: 'Most milestones are complete' };
  p.facts = facts({ weekly: [0, 2, 5] });
  await a.ui.load(false);
  const html = a.node('#view').innerHTML;
  assert.match(html, /I finally understand my exported files/);
  assert.match(html, /Import and export now share the same format/);
  assert.doesNotMatch(html, /class="spark"|class="prog"|87 %|data-mod="pulse"|data-mod="kpis"/);
  assert.match(html, /<details class="reference-fold" data-fold="history">/);
  assert.match(html, /<details class="reference-fold" data-fold="facts">/);
});

test('attention follows owner action rather than dirty file counts, local commits or missing remotes', async () => {
  const a = await app(undefined, expose), base = structuredClone(fixture().projects[0]);
  base.card.waiting_on_you = [];
  const routine = { ...structuredClone(base), id: 'routine', facts: facts({ has_remote: false, ahead: 900, dirty: { files: 600, lines_added: 200000, lines_removed: 80000, oldest_change: '2025-01-01' }, worktrees: { count: 20 } }) };
  const decision = { ...structuredClone(base), id: 'decision' }; decision.card.waiting_on_you = [{ id: 'only-question', title: 'Choose a supported format' }];
  const goal = { ...structuredClone(base), id: 'goal', goal: 'Publish', goal_due: a.state.today };
  const waiting = { ...structuredClone(base), id: 'waiting' };
  a.state.projects = [routine, decision, goal, waiting];
  a.state.tasks = [task(7, 'blocked', ['waiting'])];
  await a.ui.load(false);
  assert.equal(a.ui.risk(routine), 0);
  for (const p of [decision, goal, waiting]) assert.ok(a.ui.risk(p) > a.ui.risk(routine));
  const collision = { ...structuredClone(base), facts: facts({ collisions: [{ count: 1, files: ['src/main.rs'], a: { kind: 'main' }, b: { kind: 'worktree', name: 'feature' } }] }) };
  const before = a.ui.risk(collision);
  collision.warnings = [{ key: 'worktrees', acknowledged: true }];
  assert.ok(a.ui.risk(collision) < before);
  assert.match(a.ui.signals(collision), /Überschneidung/);
  const html = a.ui.blockProjects();
  assert.ok(html.indexOf('data-open="waiting"') < html.indexOf('data-open="routine"'));
});

test('unknown push comparison remains unknown and a configured remote never claims a backup', async () => {
  const a = await app(undefined, expose), p = a.state.projects[0];
  p.facts = facts({ ahead: null, upstream: null });
  await a.ui.load(false);
  const badges = a.ui.signals(p), table = a.ui.blockSafety();
  assert.match(badges, /Push-Stand unbekannt/);
  assert.match(badges, /Arbeitsstand sauber/);
  assert.doesNotMatch(badges, /gesichert|Backup|tag good/);
  assert.match(table, /Push-Stand unbekannt/);
  assert.match(table, /Remotes belegen keine Sicherung/);
  assert.doesNotMatch(table, />gesichert</);
});

test('project and activity unread markers follow the explicit reading state across app visits', async () => {
  const a = await app(undefined, expose), p = a.state.projects[0];
  p.card_updated_at = '2026-10-07T12:00:00Z';
  p.card.recent_changes = [{ date: '2026-10-07', title: 'First change' }, { date: '2026-10-06', title: 'Second change' }];
  p.card_unread = true; p.unread_recent_changes = [1];
  a.state.previous_visit = '2026-10-08T12:00:00Z';
  await a.ui.load(false);
  assert.equal(countUnread(a.ui.blockProjects()), 1);
  let recent = a.ui.blockRecent();
  assert.equal(countUnread(recent), 1);
  assert.match(recent, /Second change <span class="pill new">ungelesen</);
  assert.doesNotMatch(recent, /First change <span class="pill new">ungelesen</);
  p.card_unread = false; p.unread_recent_changes = [];
  a.state.previous_visit = '2025-01-01T12:00:00Z';
  await a.ui.load(true);
  assert.equal(countUnread(a.ui.blockProjects()), 0);
  assert.equal(countUnread(a.ui.blockRecent()), 0);
});

test('the idea collection and standalone task search stay reachable without registered projects', async () => {
  const a = await app((command, args, state) => {
    if (command === 'set_pref') state.prefs[args.key] = args.value;
    return {};
  }, expose);
  a.state.projects = [];
  a.state.prefs.style = 'ideas';
  a.state.ideas = [{ id: 11, text: 'A standalone reading journal', added_at: '2026-10-07' }];
  a.state.tasks = [{ ...task(8, 'done', []), title: 'Build the journal export', result: 'A standalone archive can be reopened' }];
  await a.ui.load(false);
  assert.equal(a.node('.switch').hidden, false);
  assert.match(a.node('#view').innerHTML, /A standalone reading journal/);
  assert.equal(a.ui.search('reading journal').find(r => r.ideaId).ideaId, 'idea:11');
  const results = a.ui.search('standalone archive');
  assert.equal(results[0].taskId, 8);
  const destination = a.node('.task-inspection [data-search-anchor="task:8"]');
  destination.classList = { add(value) { destination.highlight = value; } };
  destination.scrollIntoView = options => { destination.scrolled = options; };
  a.ui.pickResult({ dataset: { sres: '0' } });
  await new Promise(resolve => setImmediate(resolve));
  assert.match(a.node('#view').innerHTML, /task-inspection/);
  assert.match(a.node('#view').innerHTML, /A standalone archive can be reopened/);
  assert.equal(destination.highlight, 'search-hit');
  assert.equal(a.document.activeElement, destination);
  assert.deepEqual(a.calls.filter(c => c.command === 'set_pref').map(c => c.args.value), ['handover']);
  assert.equal(a.calls.filter(c => ['create_task', 'set_task_status'].includes(c.command)).length, 0);
});

test('Projects still provide assigned and completed task history after the last project is removed', async () => {
  const a = await app(undefined, expose);
  a.state.projects = [];
  a.state.prefs.style = 'board';
  a.state.tasks = [task(21, 'assigned', ['removed-project']), task(22, 'done', [])];
  await a.ui.load(false);
  const html = a.node('#view').innerHTML;
  assert.match(html, /data-search-anchor="task:21"/);
  assert.match(html, /data-search-anchor="task:22"/);
  assert.match(html, /abgeschlossene Aufträge/);
  assert.match(html, /data-task-status="assigned"/);
  assert.doesNotMatch(html, /vWatch konnte seine Daten nicht laden/);
});

test('opened attention, history and fact disclosures survive rendering and state refreshes', async () => {
  const a = await app(undefined, expose);
  a.state.tasks = [task(5, 'review')];
  a.state.projects[0].card.recent_changes = [{ date: a.state.today, title: 'Detailed change', detail: 'Keeps its disclosure' }];
  await a.ui.load(false);
  const recent = `recent:sample:${a.state.today}:Detailed change:Keeps its disclosure`;
  for (const id of ['attention:5', 'history', 'facts', recent]) fold(a, id, true);
  a.ui.render();
  assert.match(a.node('#view').innerHTML, /data-fold="attention:5" open/);
  a.state.prefs.style = 'board';
  await a.ui.load(false);
  assert.match(a.node('#view').innerHTML, /data-fold="history" open/);
  assert.match(a.node('#view').innerHTML, /data-fold="facts" open/);
  assert.ok(a.node('#view').innerHTML.includes(`data-fold="${recent}" open`));
  fold(a, 'history', false); a.ui.render();
  assert.match(a.node('#view').innerHTML, /data-fold="history">/);
  assert.match(a.node('#view').innerHTML, /data-fold="facts" open/);
  a.state.prefs.style = 'handover';
  await a.ui.load(false);
  assert.match(a.node('#view').innerHTML, /data-fold="attention:5" open/);
});

test('the footer offers only collapsed sections in the current area without rewriting legacy preferences', async () => {
  const a = await app(undefined, expose);
  const legacy = ['pulse', 'kpis', 'cards', 'projects', 'focus', 'changes'];
  a.state.prefs.hidden_modules = [...legacy];
  a.state.prefs.style = 'board';
  await a.ui.load(false);
  let html = a.node('#foot').innerHTML;
  assert.match(html, /data-mod-toggle="projects"/);
  assert.doesNotMatch(html, /data-mod-toggle="(?:pulse|kpis|cards|focus|changes)"/);
  a.state.prefs.style = 'handover';
  await a.ui.load(false);
  html = a.node('#foot').innerHTML;
  assert.doesNotMatch(html, /data-mod-toggle=/);
  assert.deepEqual(a.state.prefs.hidden_modules, legacy);
  assert.equal(a.calls.filter(c => c.command === 'set_pref').length, 0);
});
